use crate::authentication::openid::{list_available_idp, retrieve_user_info};
use crate::authentication::token::{generate_jwt_token, COOKIE_NAME};
use crate::authentication::{jwt_auth, token_cache};
use crate::database::user_db::get_user_by_email;
use crate::features::config::{get_external_sbmi_host, is_prod_mode, root_user_email};
use crate::handler::models::responses::{AuthResponse, LoginResponse, TokenValidationResponse};
use crate::handler::{main_hdl, policy};
use crate::state::AppState;
use crate::utils::AppError;
use actix_web::cookie::time::Duration as ActixWebDuration;
use actix_web::cookie::{Cookie, SameSite};
use actix_web::http::StatusCode;
use actix_web::{get, post, web, HttpResponse, Responder};
use serde_json::json;
use tracing::error;

const AUTH_COMMON_TAG: &str = "Authentication";

#[utoipa::path(
    post,
    path = "/auth/dev/login",
    tag = AUTH_COMMON_TAG,
    responses(
        (status = 200, description= "Returns the authentication token for the root user.", body = LoginResponse),
        (status = 404, description= "Returns a not found error in production mode, the dev login is disabled there."),
        (status = 500, description= "Returns an error if no root user is configured, it couldn't be retrieved or the token couldn't be generated."),
    )
)]
#[post("/dev/login")]
async fn login_user_handler(data: web::Data<AppState>) -> Result<HttpResponse, AppError> {
    // Disabled in prod, shouldn't even be registered?
    if is_prod_mode(&data.cfg) {
        // The dev login doesn't exist in prod mode
        return Err(AppError::not_found("feature disabled"));
    }

    // In dev mode we return a token for the root user
    let root_email = match root_user_email(&data) {
        Some(v) => v,
        // Server side configuration issue
        None => return Err(AppError::internal("no root user set")),
    };

    // The root user is created during development setup, so a missing one is a server side issue
    let user = match get_user_by_email(&root_email, &data).await {
        Ok(v) => match v {
            Some(u) => u,
            None => return Err(AppError::internal("root user does not exist")),
        },
        Err(err) => {
            error!("get_user_by_email failed with {}", err);
            return Err(AppError::internal("internal error while fetching root user"));
        }
    };

    let access_token_details =
        match generate_jwt_token(user.id, data.jwt.max_age, &data.jwt.private_key) {
            Ok(token_details) => token_details,
            Err(e) => return Err(AppError::internal(e.to_string())),
        };

    let token = access_token_details.token.to_owned().unwrap();

    let cookie = Cookie::build(COOKIE_NAME, token.clone())
        .path("/")
        .max_age(ActixWebDuration::new(60 * data.jwt.max_age, 0))
        .http_only(true)
        .same_site(SameSite::Strict)
        .finish();

    token_cache::register_token(access_token_details.token_uuid, access_token_details);

    Ok(HttpResponse::Ok()
        .cookie(cookie)
        .json(json!({"jwt": token})))
}

#[utoipa::path(
    get,
    path = "/auth/logout",
    tag = AUTH_COMMON_TAG,
    responses(
        (status = 200, description= "Returns ok on successful logout."),
    )
)]
#[get("/logout")]
async fn logout_user_handler(jwt: jwt_auth::JwtMiddleware) -> impl Responder {
    if jwt.token_id.is_some() {
        token_cache::unregister_token(jwt.token_id.unwrap());
    }

    let cookie = Cookie::build(COOKIE_NAME, "")
        .path("/")
        .max_age(ActixWebDuration::new(-1, 0))
        .http_only(true)
        .same_site(SameSite::Strict)
        .finish();

    HttpResponse::Ok().cookie(cookie).json(json!({}))
}

#[utoipa::path(
    get,
    path = "/auth/validate",
    tag = AUTH_COMMON_TAG,
    responses(
        (status = 200, description= "Returns the id of the token's user if the token is still valid.", body = TokenValidationResponse),
        (status = 401, description= "Returns an unauthorized error if no token was provided, the token is invalid or expired, \
        or its user does not exist (anymore) or is not verified."),
    ),
    security(("JWT" = [])),
)]
#[get("/validate")]
async fn validate_token_handler(
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Invalid or expired tokens are already rejected by the JwtMiddleware

    let user_id = policy::require_login(jwt.user_id, &data).await?;

    Ok(HttpResponse::Ok().json(TokenValidationResponse { user_id }))
}

//
// --- OpenID Connect
//

const AUTH_OPENID_TAG: &str = "Authentication / OpenID Connect";

#[utoipa::path(
    get,
    path = "/auth/openid/list_idps",
    tag = AUTH_OPENID_TAG,
    responses(
        (status = 200, description= "Returns a list of all successfully configured OpenID endpoints."),
    )
)]
#[get("/openid/list_idps")]
async fn openid_available_auth_handler(data: web::Data<AppState>) -> impl Responder {
    main_hdl::json_ok(&list_available_idp(&data).await)
}

#[utoipa::path(
    get,
    path = "/auth/openid/callback",
    tag = AUTH_OPENID_TAG,
    responses(
        (status = 200, description= "Called by IDP after authentication."),
    )
)]
#[get("/openid/callback")]
async fn openid_auth_callback_handler(
    data: web::Data<AppState>,
    params: web::Query<AuthResponse>,
) -> Result<HttpResponse, AppError> {
    let res = retrieve_user_info(params.into_inner(), &data).await;
    if let Err(err) = res {
        error!("retrieve_user_info failed with: {:?}", err);
        return Err(AppError::unauthorized("Authentication failed"));
    }

    let user = res?;
    if !user.verified {
        return Err(AppError::unauthorized("User has not been verified yet"));
    }

    let access_token_details =
        match generate_jwt_token(user.id, data.jwt.max_age, &data.jwt.private_key) {
            Ok(token_details) => token_details,
            // Token generation failures after an OpenID login are answered with 502 (BAD_GATEWAY)
            Err(e) => {
                return Err(AppError::InternalError {
                    status: Some(StatusCode::BAD_GATEWAY),
                    msg: Some(e.to_string()),
                })
            }
        };

    let token = access_token_details.token.to_owned().unwrap();

    let cookie = Cookie::build(COOKIE_NAME, token.clone())
        .path("/")
        .max_age(ActixWebDuration::new(60 * data.jwt.max_age, 0))
        .http_only(true)
        .finish();

    token_cache::register_token(access_token_details.token_uuid, access_token_details);

    Ok(HttpResponse::TemporaryRedirect()
        .cookie(cookie)
        .insert_header((
            "Location",
            format!("{}?jwt={}", get_external_sbmi_host(&data.cfg), token),
        ))
        .finish())
}

/* ------------------------------------------------ Tests ------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::auth::tests::login;
    use crate::test::users::tests::{JANE, JOHN};
    use crate::test::utils::tests::{create_test_app, execute_request};
    use actix_http::Method;
    use actix_web::http::StatusCode;
    use serde_json::Value;
    use sqlx::PgPool;

    #[sqlx::test(migrations = "../migrations", fixtures("users"))]
    async fn test_logout(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        // Logout with logged-in user --- Should succeed

        let token = login(&JOHN, &state).await;
        let token_details = token_cache::get_token_by_string(token.to_owned()).unwrap();

        let _ = execute_request(
            "/auth/logout",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if token is removed from cache

        assert!(!token_cache::has_token(token_details.token_uuid).0);

        // Logout again, should fail since token is invalidated --- Should fail

        let _ = execute_request(
            "/auth/logout",
            Method::GET,
            None,
            None::<Value>,
            Some(token),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // Logout again without token --- Should succeed

        let _ = execute_request(
            "/auth/logout",
            Method::GET,
            None,
            None::<Value>,
            None,
            StatusCode::OK,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users"))]
    async fn test_validate_token(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        // Valid token of a verified user --- Should succeed

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            "/auth/validate",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        assert_eq!(
            body["user_id"].as_str().unwrap().to_lowercase(),
            JOHN.id.to_string().to_lowercase()
        );

        // No token --- Should fail

        let _ = execute_request(
            "/auth/validate",
            Method::GET,
            None,
            None::<Value>,
            None,
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // Token of a not verified user --- Should fail

        let jane_token = login(&JANE, &state).await;

        let _ = execute_request(
            "/auth/validate",
            Method::GET,
            None,
            None::<Value>,
            Some(jane_token),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // Token after logout --- Should fail

        let _ = execute_request(
            "/auth/logout",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        let _ = execute_request(
            "/auth/validate",
            Method::GET,
            None,
            None::<Value>,
            Some(token),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;
    }
}
