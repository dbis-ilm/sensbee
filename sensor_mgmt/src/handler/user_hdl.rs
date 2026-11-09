use crate::authentication::jwt_auth;
use crate::database::models::user::*;
use crate::database::user_db::{is_admin_user, is_root_user, register_user};
use crate::database::{role_db, user_db};
use crate::features::cache;
use crate::handler::models::requests::{EditUserInfoRequest, RegisterUserRequest};
use crate::handler::models::responses::GenericUuidResponse;
use crate::handler::{main_hdl, policy};
use crate::state::AppState;
use crate::utils::AppError;
use actix_web::{delete, get, post, web, HttpResponse};

/* ------------------------------------------------ User ------------------------------------------------------------ */

const COMMON_TAG: &str = "Users";

#[utoipa::path(
    get,
    path = "/api/users/list",
    tag = COMMON_TAG,
    responses(
        (status = 200, description= "Returns a list of registered users in the system.", body = Vec<UserInfo>),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not allowed to perform the operation (e.g. not an admin)."),
    ),
    security(("JWT" = [])),
)]
#[get("/users/list")]
async fn list_users_handler(
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Only admins can list users

    policy::require_admin(jwt.user_id, &state).await?;

    let result = user_db::user_list(&state).await;

    main_hdl::json_result(result)
}

#[utoipa::path(
    post,
    path = "/api/users/register",
    request_body(
        content_type = "application/json",
        content = RegisterUserRequest,
        description = "Details of the user to register.",
    ),
    tag = COMMON_TAG,
    responses(
        (status = 200, description= "Returns the uuid of the created user.", body = GenericUuidResponse),
        (status = 400, description= "Returns a bad request error if a user with the email already exists."),
        (status = 500, description= "Returns an error if the registration failed."),
    )
)]
#[post("/users/register")]
async fn register_user_handler(
    body: web::Json<RegisterUserRequest>,
    data: web::Data<AppState>,
) -> Result<HttpResponse, AppError> { // TODO: Think if we even need this path when using Oauth now??
    let result = register_user(body.into_inner(), &data).await;

    // Only send user_id back
    // TODO use generic uuid response here?
    main_hdl::json_result(result.map(|user| user.id))
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/edit/verify",
    params( ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the verification was successful."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not allowed to perform the operation (e.g. not an admin)."),
        (status = 404, description= "Returns a not found error if the user does not exist."),
        (status = 500, description= "Returns an error if the user couldn't be verified."),
    ),
    security(("JWT" = [])),
)]
#[post("/users/{id}/edit/verify")]
async fn verify_user_handler(
    target_user: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Only admins may verify users

    let target_id = target_user.into_inner();

    policy::require_admin(jwt.user_id, &state).await?;

    user_db::verify_user(target_id, &state).await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    get,
    path = "/api/users/{id}/info",
    params( ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Returns the detailed user info.", body = UserInfo),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided.<br>\
        Users may access their own info, other users can only be inspected by an admin."),
        (status = 403, description= "Returns a forbidden error if a non-admin user requests the info of another user."),
        (status = 404, description= "Returns a not found error if the user does not exist."),
        (status = 500, description= "Returns an error if the user couldn't be retrieved."),
    ),
    security(("JWT" = [])),
)]
#[get("/users/{id}/info")]
async fn get_user_info_handler(
    target_user: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Each user can get its own info, only admins can get info of other users

    let user_id = jwt.user_id;
    let target_id = target_user.into_inner();

    match user_id == Some(target_id) {
        true => policy::require_login(user_id, &state).await?, // Same user - needs login
        false => policy::require_admin(user_id, &state).await?, // Different user - needs admin
    };

    let result = cache::request_user(target_id, &state).await;

    main_hdl::json_result(result.ok_or(AppError::not_found(format!("User with id {} not found!", target_id))))
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/edit/info",
    params(
        ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string())),
    ),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the information was updated."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided.<br>\
        Users may edit their own info, Admins can edit any user."),
        (status = 403, description= "Returns a forbidden error if a non-admin user edits another user."),
        (status = 400, description= "Returns a bad request error if the new name or email is empty."),
        (status = 404, description= "Returns a not found error if the user does not exist."),
        (status = 500, description= "Returns an error if the user couldn't be edited."),
    ),
    security(("JWT" = [])),
)]
#[post("/users/{id}/edit/info")]
async fn edit_user_info_handler(
    target_user: web::Path<uuid::Uuid>,
    new_info: web::Json<EditUserInfoRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = jwt.user_id;
    let target_id = target_user.into_inner();

    // Access Validation
    match user_id == Some(target_id) {
        true => policy::require_login(user_id, &state).await?, // Same user - needs login
        false => policy::require_admin(user_id, &state).await?, // Different user - needs admin
    };

    user_db::edit_user_info(target_id, new_info.into_inner(), &state).await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    delete,
    path = "/api/users/{id}/delete",
    params( ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT on successful deletion of the user."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not allowed to perform the operation (e.g. not an admin)."),
        (status = 404, description= "Returns a not found error if the user does not exist."),
        (status = 500, description= "Returns an error if the user couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/users/{id}/delete")]
async fn delete_user_handler(
    target_user: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Each user may delete his own account, only admins can delete other users
    // Sensors owned by the deleted user become system sensors

    let user_id = jwt.user_id;
    let target_id = target_user.into_inner();

    if user_id == Some(target_id) {
        // Same user - needs login
        policy::require_login(user_id, &state).await?;
    } else {
        // Different user - needs admin
        let admin_id = policy::require_admin(user_id, &state).await?;

        // If target is root -> we don't allow deletion
        if is_root_user(target_id, &state).await {
            return Err(AppError::forbidden("Root user cant be removed"));
        }

        // if target is admin -> check if requester is root
        if is_admin_user(target_id, &state).await && !is_root_user(admin_id, &state).await {
            return Err(AppError::forbidden("You must be root to remove an admin"));
        }
    }

    user_db::delete_user(target_id, &state).await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/role/{role_id}/assign",
    params(
        ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string())),
        ("role_id" = String, Path, description = "The id of the role to assign", example = json!(uuid::Uuid::new_v4().to_string())),
    ),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the role was assigned successfully."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not allowed to perform the operation (e.g. not an admin)."),
        (status = 404, description= "Returns a not found error if the user or the role does not exist."),
        (status = 500, description= "Returns an error if the role couldn't be assigned."),
    ),
    security(("JWT" = [])),
)]
#[post("/users/{id}/role/{role_id}/assign")]
async fn assign_role_handler(
    params: web::Path<(uuid::Uuid, uuid::Uuid)>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let admin_id = policy::require_admin(jwt.user_id, &state).await?;

    let params = params.into_inner();
    let target_user_id = params.0;
    let role_id = params.1;

    // This endpoint is not allowed to assign system roles besides the admin role
    match cache::request_role(role_id, &state).await {
        Some(role) => {
            if role.system && !role.is_admin() {
                return Err(AppError::forbidden("only admin system role can be assigned"));
            }
        }
        None => (),
    };

    role_db::assign_role(
        target_user_id,
        role_id,
        is_root_user(admin_id, &state).await,
        &state,
    )
    .await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    delete,
    path = "/api/users/{id}/role/{role_id}/revoke",
    params(
        ("id" = String, Path, description = "The uuid of the user", example = json!(uuid::Uuid::new_v4().to_string())),
        ("role_id" = String, Path, description = "The id of the role to remove"),
    ),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the role was revoked successfully."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is not an admin, the role is a system role other than admin or the admin role should be revoked from the requesting user."),
        (status = 404, description= "Returns a not found error if the user or the role does not exist."),
        (status = 500, description= "Returns an error if the role couldn't be revoked."),
    ),
    security(("JWT" = [])),
)]
#[delete("/users/{id}/role/{role_id}/revoke")]
async fn revoke_role_handler(
    params: web::Path<(uuid::Uuid, uuid::Uuid)>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let admin_id = policy::require_admin(jwt.user_id, &state).await?;

    let params = params.into_inner();
    let target_user_id = params.0;
    let role_id = params.1;

    // This endpoint is not allowed to revoke system roles besides the admin role
    match cache::request_role(role_id, &state).await {
        Some(role) => {
            if role.system && !role.is_admin() {
                return Err(AppError::forbidden("only admin system role can be revoked"));
            }

            // Don't admins to remove their own admin role
            if role.is_admin() && admin_id == target_user_id {
                return Err(AppError::forbidden("admin role can't be revoked from yourself"));
            }
        }
        None => (),
    };

    role_db::revoke_role(
        target_user_id,
        role_id,
        is_root_user(admin_id, &state).await,
        &state,
    )
    .await?;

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
    use crate::database::models::user::UserInfo;
    use crate::database::user_db;
    use crate::features::cache;
    use crate::handler::models::requests::EditUserInfoRequest;
    use crate::test::auth::tests::login;
    use crate::test::roles::tests::{
        TEST_ROLE, TEST_ROLE2, TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID, TEST_SYS_ROLE,
        TEST_SYS_ROLE2,
    };
    use crate::test::sensors::tests::{create_test_api_keys, create_test_sensors_new};
    use crate::test::users::tests::{ANNE, JACK, JANE, JOHN};
    use crate::test::utils::tests::{create_test_app, execute_request, test_invalid_auth};
    use actix_http::{Method, StatusCode};
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use std::str::FromStr;
    use uuid::Uuid;

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_list_users(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth("/api/users/list", Method::GET, None::<Value>, &state, &app).await;

        // --- List users as John - Should fail (not admin) ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            "/api/users/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make John admin and list users - Should succeed ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let body = execute_request(
            "/api/users/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if all users and their roles are listed correctly

        let user_entries: Vec<UserInfo> = body
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .map(|entry| {
                serde_json::from_value(entry.to_owned()).expect("Failed to parse user list entry")
            })
            .collect();

        for user in user_entries {
            if user.email == JOHN.email {
                assert!(user.id == JOHN.id && user.name == JOHN.name);

                // Check roles
                let required_roles = vec![TEST_SYS_ROLE, TEST_ROLE, ROLE_SYSTEM_ADMIN];
                let john_roles: Vec<Uuid> = user.roles.iter().map(|r| r.id.clone()).collect();

                assert!(required_roles.iter().all(|item| john_roles.contains(item)));
                assert!(john_roles.iter().all(|item| required_roles.contains(item)));
            } else if user.email == ANNE.email {
                assert!(user.id == ANNE.id && user.name == ANNE.name);

                // Check roles
                let required_roles = vec![TEST_SYS_ROLE];
                let ann_roles: Vec<Uuid> = user.roles.iter().map(|r| r.id.clone()).collect();

                assert!(required_roles.iter().all(|item| ann_roles.contains(item)));
                assert!(ann_roles.iter().all(|item| required_roles.contains(item)));
            }
        }
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users"))]
    async fn test_register_user(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        // --- Register existing user - should not work ---

        let payload = json!({
            "name": "John Doe",
            "email": JOHN.email,
        });

        let _ = execute_request(
            "/api/users/register",
            Method::POST,
            None,
            Some(payload),
            None,
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- Register new user - should work  ---

        let payload = json!({
            "name": "Jim Dim",
            "email": "jim@gmail.com",
        });

        let body = execute_request(
            "/api/users/register",
            Method::POST,
            None,
            Some(payload.clone()),
            None,
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if user exists with correct values

        let user = user_db::get_user_by_id(Uuid::from_str(body.as_str().unwrap()).unwrap(), &state)
            .await
            .unwrap();

        assert!(user.name.eq(&payload["name"]) && user.email.eq(&payload["email"]));

        // Check if user has one correct role - the user role

        let mut con = state.db.begin().await.unwrap();

        let roles = role_db::get_user_roles(user.id, con.as_mut())
            .await
            .unwrap();

        let _ = con.commit().await;

        assert!(roles.len() == 1 && roles.get(0).unwrap().id == ROLE_SYSTEM_USER);
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users"))]
    async fn test_verify_user(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth(
            format!("/api/users/{}/edit/verify", JANE.id).as_str(),
            Method::POST,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Verify as John (no admin) - should fail ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/users/{}/edit/verify", JANE.id),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make John admin and verify Jane - should succeed

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/users/{}/edit/verify", JANE.id),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Verify already verified user - should succeed

        let _ = execute_request(
            &format!("/api/users/{}/edit/verify", ANNE.id),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Verify non-existent user as admin - should fail

        let _ = execute_request(
            &format!("/api/users/{}/edit/verify", Uuid::new_v4()),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_user_info(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth(
            format!("/api/users/{}/info", JOHN.id).as_str(),
            Method::GET,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Get info of John Doe (with his own login) - should succeed ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            &format!("/api/users/{}/info", JOHN.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if result has the correct data

        let user: UserInfo = serde_json::from_value(body).unwrap();

        assert_eq!(user.id, JOHN.id);
        assert_eq!(user.name, JOHN.name);
        assert_eq!(user.email, JOHN.email);
        assert_eq!(user.verified, JOHN.verified);

        // Check roles
        let required_roles = vec![TEST_SYS_ROLE, TEST_ROLE];
        let john_roles: Vec<Uuid> = user.roles.iter().map(|r| r.id.clone()).collect();

        assert!(required_roles.iter().all(|item| john_roles.contains(item)));
        assert!(john_roles.iter().all(|item| required_roles.contains(item)));

        // --- List info of Anne Clark as user John Doe (not admin)  - should fail

        let _ = execute_request(
            &format!("/api/users/{}/info", ANNE.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make John admin and get info of Anne Clark - should succeed

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/users/{}/info", ANNE.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Get info of non-existent user - should fail

        let _ = execute_request(
            &format!("/api/users/{}/info", Uuid::new_v4()),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_edit_user(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        // --- make sure that unauthorized calls get a 401

        // NOTE Without these params we get a 400 instead of the expected 401
        let some_payload = json!({
            "name": &JOHN.name,
            "email": &JOHN.email,
        });
        let payload: EditUserInfoRequest = serde_json::from_value(some_payload.clone()).unwrap();
        test_invalid_auth(
            format!("/api/users/{}/edit/info", JOHN.id).as_str(),
            Method::POST,
            Some(payload),
            &state,
            &app,
        )
        .await;

        // --- base case - let a user edit their own information - should work

        let token = login(&JOHN, &state).await;
        let body = execute_request(
            &format!("/api/users/{}/info", JOHN.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;
        let base_user: UserInfo = serde_json::from_value(body).unwrap();

        // create updated info
        let payload = json!({
            "name": "John Doe-Dove",
            "email": format!("other_{:?}",JOHN.email),
        });
        let proposed_user_info_changes: EditUserInfoRequest =
            serde_json::from_value(payload.clone()).unwrap();

        let _ = execute_request(
            &format!("/api/users/{}/edit/info", base_user.id),
            Method::POST,
            None,
            Some(proposed_user_info_changes.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Validate that the values have been updated
        let updated_user_info = execute_request(
            &format!("/api/users/{}/info", JOHN.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        assert_eq!(updated_user_info["name"], payload["name"]);
        assert_eq!(updated_user_info["email"], payload["email"]);

        // --- a non admin user tries to edit another user -- should fail

        let _ = execute_request(
            &format!("/api/users/{}/edit/info", &JANE.id),
            Method::POST,
            None,
            Some(proposed_user_info_changes),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- empty but valid payload -- should fail

        let nearly_empty_payload = json!({
            "name": "",
            "email": "",
        });
        let proposed_user_info_changes: EditUserInfoRequest =
            serde_json::from_value(nearly_empty_payload.clone()).unwrap();

        let _ = execute_request(
            &format!("/api/users/{}/edit/info", base_user.id),
            Method::POST,
            None,
            Some(proposed_user_info_changes.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- an admin should be able to change the information of any other user -- should work

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let admin_req_payload = json!({
            "name": "A name",
            "email": "a@email",
        });
        let proposed_user_info_changes_by_admin: EditUserInfoRequest =
            serde_json::from_value(admin_req_payload.clone()).unwrap();

        let _ = execute_request(
            &format!("/api/users/{}/edit/info", JANE.id),
            Method::POST,
            None,
            Some(proposed_user_info_changes_by_admin.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Validate that the values have been updated
        let updated_user_info = execute_request(
            &format!("/api/users/{}/info", JANE.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        assert_eq!(updated_user_info["name"], admin_req_payload["name"]);
        assert_eq!(updated_user_info["email"], admin_req_payload["email"]);

        // --- edit a non-existing user -- should fail

        let _ = execute_request(
            &format!("/api/users/{}/edit/info", Uuid::new_v4()),
            Method::POST,
            None,
            Some(proposed_user_info_changes_by_admin.clone()),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_delete_user(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        let test_sens = create_test_sensors_new(&state).await;

        test_invalid_auth(
            format!("/api/users/{}/delete", JOHN.id).as_str(),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Delete Anne as John while both only have user roles - should fail ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/users/{}/delete", ANNE.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make John and Anne admin and delete Anne Clark - should fail

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");
        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/users/{}/delete", ANNE.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Revoke admin from Anne and delete her as John - Should succeed ---

        role_db::revoke_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/users/{}/delete", ANNE.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Delete non-existing user as john (admin) - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/delete", Uuid::new_v4()),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Assign John and Jack the root role and delete John as Jack - should fail ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ROOT, true, &state)
            .await
            .expect("Failed to make John root!");
        role_db::assign_role(JACK.id, ROLE_SYSTEM_ROOT, true, &state)
            .await
            .expect("Failed to make Jack root!");

        let _ = execute_request(
            &format!("/api/users/{}/delete", JACK.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Revoke root role and assign admin then try to delete again - should work ---

        role_db::revoke_role(JACK.id, ROLE_SYSTEM_ROOT, true, &state)
            .await
            .expect("Failed to revoke root from Jack!");
        role_db::assign_role(JACK.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Jack admin!");

        let _ = execute_request(
            &format!("/api/users/{}/delete", JACK.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Delete John Doe (with his own login) - should succeed ---

        let _ = execute_request(
            &format!("/api/users/{}/delete", JOHN.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Check if his sensor is now a system sensor

        let sensor = cache::request_sensor(test_sens.johns_sensor.id, &state)
            .await
            .unwrap();

        assert!(sensor.owner.is_none());

        // --- Delete John Doe again with his own login - should fail (his user doesn't exist anymore) ---

        let _ = execute_request(
            &format!("/api/users/{}/delete", JOHN.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_assign_role(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_invalid_auth(
            format!("/api/users/{}/role/{}/assign", JOHN.id, TEST_ROLE2).as_str(),
            Method::POST,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Try to assign a new role to John as John - Should fail (not admin) ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, TEST_ROLE2),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Assign any default system role as John - should fail ---
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ROOT),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ADMIN),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_USER),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_GUEST),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make Anne admin and try to assign a new role to John - Should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, TEST_ROLE2),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Assign a role to John as Anne that does not exist - should fail ---

        let _ = execute_request(
            &format!(
                "/api/users/{}/role/{}/assign",
                JOHN.id, TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID
            ),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Assign a system role to John as Anne - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, TEST_SYS_ROLE2),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Assign any default system role as Anne - should fail ---
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ROOT),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        // internal error as this is a double assignment
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ADMIN),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_USER),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_GUEST),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Assign a role to John as Anne that he already possess - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, TEST_ROLE2),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        )
        .await;

        // --- Assign a role to a non-existing user as Anne - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", Uuid::new_v4(), TEST_ROLE2),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Assign root role to anne and make john Admin -- should work ---
        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ROOT, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ADMIN),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Assign any other default system role as Anne - should fail ---
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_ROOT),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_USER),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/assign", JOHN.id, ROLE_SYSTEM_GUEST),
            Method::POST,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_revoke_role(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        let test_sens = create_test_sensors_new(&state).await;
        let test_keys = create_test_api_keys(&state).await;

        test_invalid_auth(
            format!("/api/users/{}/role/{}/revoke", JOHN.id, TEST_ROLE2).as_str(),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Try to revoke a role from John as John - Should fail (not admin) ---

        let token = login(&JOHN, &state).await;

        // --- Revoke the test role as non admin user john - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, TEST_ROLE),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Revoke any default system role as John - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_ROOT),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_ADMIN),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_USER),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_GUEST),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Make Anne admin and try to revoke a non-existing role from John - Should fail ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!(
                "/api/users/{}/role/{}/revoke",
                JOHN.id, TEST_ROLE_THAT_NOT_EXISTS_BUT_IS_VALID
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Revoke an existing system role from John - Should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, TEST_SYS_ROLE),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Revoke any default system role as anne with admin role - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", ANNE.id, ROLE_SYSTEM_ROOT),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", ANNE.id, ROLE_SYSTEM_ADMIN),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", ANNE.id, ROLE_SYSTEM_USER),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", ANNE.id, ROLE_SYSTEM_GUEST),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Force revoke system role from John and check if his api keys were removed ---

        role_db::revoke_role(JOHN.id, TEST_SYS_ROLE, true, &state)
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

        // --- Revoke an existing non-system role from John - Should succeed ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, TEST_ROLE),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Revoke an existing role from a non-existing user - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", Uuid::new_v4(), TEST_ROLE),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // Assign root role and revoke admin - should work ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ROOT, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_ADMIN),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Revoke any other system role - should fail ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_ROOT),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_USER),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;
        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", JOHN.id, ROLE_SYSTEM_GUEST),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Revoke admin from yourself as root - should fail, Anne must stay admin ---

        let _ = execute_request(
            &format!("/api/users/{}/role/{}/revoke", ANNE.id, ROLE_SYSTEM_ADMIN),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        assert!(is_admin_user(ANNE.id, &state).await);
    }
}
