use super::models::requests::CreateRoleRequest;
use crate::authentication::jwt_auth;
use crate::database::models::role::Role;
use crate::database::role_db;
use crate::handler::{main_hdl, policy};
use crate::state::AppState;
use crate::utils::AppError;
use actix_web::{delete, get, post, web, HttpResponse};

/* ------------------------------------------------ Roles -------------------------------------------------- */

const COMMON_TAG: &str = "Roles";

#[utoipa::path(
    get,
    path = "/api/roles/list",
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Returns a list of existing roles in the system.", body = Vec<Role>),
        (status = 401, description = "Returns an unauthorized error if no valid token was provided."),
    ),
    security(("JWT" = [])),
)]
#[get("/roles/list")]
async fn list_roles_handler(
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Every user may list all roles in the system (required for sensor permissions assignment)

    policy::require_login(jwt.user_id, &state).await?;

    let result = role_db::list_roles(&state).await;

    main_hdl::json_result(result)
}

#[utoipa::path(
    post,
    path = "/api/roles/create",
    request_body(
        content = CreateRoleRequest,
        description = "Name of the role to be created.",
    ),
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Returns the role on successful creation.", body = Role),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not an admin."),
        (status = 500, description= "Returns an error if the role couldn't be created."),
    ),
    security(("JWT" = [])),
)]
#[post("/roles/create")]
async fn create_role_handler(
    body: web::Json<CreateRoleRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Only admins may create new roles

    policy::require_admin(jwt.user_id, &state).await?;

    let result = role_db::create_role(body.name.clone(), &state).await;

    main_hdl::json_result(result)
}

#[utoipa::path(
    delete,
    path = "/api/roles/{id}/delete",
    params( ("id" = String, Path, description = "The uuid of the role", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT on the successful deletion."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not an admin."),
        (status = 400, description= "Returns a bad request error if the role is a system role."),
        (status = 404, description= "Returns a not found error if the role does not exist."),
        (status = 500, description= "Returns an error if the role couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/roles/{id}/delete")]
async fn delete_role_handler(
    params: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Only admins may delete existing roles

    policy::require_admin(jwt.user_id, &state).await?;

    let id = params.into_inner();

    role_db::delete_role(id, false, &state).await?;

    Ok(main_hdl::no_content())
}

/* ------------------------------------------------ Tests ------------------------------------------------------------ */

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::models::api_key::ApiKey;
    use crate::database::models::role::{
        ROLE_SYSTEM_ADMIN, ROLE_SYSTEM_GUEST, ROLE_SYSTEM_ROOT, ROLE_SYSTEM_USER,
    };
    use crate::features::cache;
    use crate::test::auth::tests::login;
    use crate::test::roles::tests::{
        TEST_ROLE, TEST_ROLE2, TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID, TEST_SYS_ROLE,
        TEST_SYS_ROLE2,
    };
    use crate::test::sensors::tests::create_test_api_keys;
    use crate::test::sensors::tests::create_test_sensors_new;
    use crate::test::users::tests::{ANNE, JOHN};

    use crate::test::utils::tests::{create_test_app, execute_request, test_invalid_auth};
    use actix_http::{Method, StatusCode};
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use uuid::Uuid;

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles"))]
    async fn test_list_roles(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth("/api/roles/list", Method::GET, None::<Value>, &state, &app).await;

        // -- List all roles as normal user - Should succeed --

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            "/api/roles/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if all roles are present

        let required_roles = vec![
            TEST_SYS_ROLE,
            TEST_ROLE,
            TEST_SYS_ROLE2,
            TEST_ROLE2,
            ROLE_SYSTEM_ADMIN,
            ROLE_SYSTEM_USER,
            ROLE_SYSTEM_GUEST,
            ROLE_SYSTEM_ROOT,
        ];

        let present_role_names: Vec<Uuid> = body
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .map(|entry| {
                entry
                    .get("id")
                    .and_then(|id| id.as_str())
                    .map(|s| Uuid::parse_str(&s.to_string()).unwrap())
                    .unwrap_or_default()
            })
            .collect();

        // Check in both directions if required and present are equal

        assert!(required_roles
            .iter()
            .all(|item| present_role_names.contains(item)));
        assert!(present_role_names
            .iter()
            .all(|item| required_roles.contains(item)));
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles"))]
    async fn test_create_role(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth(
            "/api/roles/create",
            Method::POST,
            Some(json!({"name":"new_role"})),
            &state,
            &app,
        )
        .await;

        // --- Create new role as normal user - Should fail ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            "/api/roles/create",
            Method::POST,
            None,
            Some(json!({"name":"new_role"})),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Create new role as admin user - Should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            "/api/roles/create",
            Method::POST,
            None,
            Some(json!({"name":"new_role"})),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Create duplicated role as admin user - Should fail ---

        let _ = execute_request(
            "/api/roles/create",
            Method::POST,
            None,
            Some(json!({"name":"new_role"})),
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_delete_role(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        let test_sens = create_test_sensors_new(&state).await;
        let test_keys = create_test_api_keys(&state).await;

        test_invalid_auth(
            format!("/api/roles/{}/delete", TEST_ROLE).as_str(),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Delete existing non-system role as normal user - Should fail ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            format!("/api/roles/{}/delete", TEST_ROLE).as_str(),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Delete existing non-system role as admin user - Should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            format!("/api/roles/{}/delete", TEST_ROLE).as_str(),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Check if john is no longer assigned to this role

        let john = cache::request_user(JOHN.id, &state).await.unwrap();

        assert!(john.roles.iter().find(|r| r.id.eq(&TEST_ROLE)).is_none());

        // --- Delete non-existing role as admin user - Should fail ---

        let _ = execute_request(
            format!(
                "/api/roles/{}/delete",
                TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID
            )
            .as_str(),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Delete existing system role as admin user - Should fail ---

        let _ = execute_request(
            format!("/api/roles/{}/delete", TEST_SYS_ROLE).as_str(),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- Force delete system role and check if johns api keys were removed ---

        role_db::delete_role(TEST_SYS_ROLE, true, &state)
            .await
            .unwrap();

        let john_keys: Vec<ApiKey> = test_keys
            .iter()
            .filter(|k| k.user_id == JOHN.id && k.sensor_id == test_sens.annes_sensor.id)
            .cloned()
            .collect();

        assert_eq!(john_keys.len(), 2);

        for k in john_keys {
            assert!(cache::request_api_key(k.id, &state).await.is_none());
        }
    }
}
