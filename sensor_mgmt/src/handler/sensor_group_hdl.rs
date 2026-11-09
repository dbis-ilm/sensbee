use crate::authentication::jwt_auth;
use crate::database::models::sensor_group::{SensorGroupInfo, ShortGroupInfo};
use crate::database::sensor_group_db;
use crate::database::sensor_group_db::{add_sensor_to_group, create_group, delete_group, edit_group};
use crate::database::user_db::is_admin_user;
use crate::features::cache;
use crate::features::user_sens_perm::UserSensorPerm;
use crate::handler::models::requests::{AddSensorToGroupDataMigrationMode, AddSensorToGroupRequest, CreateGroupMemberRequest, CreateSensorGroupRequest, CreateSensorRequest, EditSensorGroupRequest};
use crate::handler::models::responses::{GenericUuidResponse};
use crate::handler::{main_hdl, policy};
use crate::state::AppState;
use crate::utils::AppError;
use actix_web::{delete, get, post, web, HttpResponse};
use uuid::Uuid;
use crate::database::sensor_db::{create_sensor, delete_sensor};

const COMMON_TAG: &str = "Sensor Groups";

/* ------------------------------------------- List/Info ------------------------------------------- */

/// Ensures that the given user has management access permissions to the requested sensor group.
async fn validate_group_management_access(
    user_id: Option<Uuid>,
    group_id: Uuid,
    state: &web::Data<AppState>,
) -> Result<SensorGroupInfo, AppError> {
    // User must be logged in

    let login_id = policy::require_login(user_id, state).await?;

    // Sensor group must exist

    let Some(group) = cache::request_group(group_id, state).await else {
        return Err(AppError::not_found(format!("Sensor Group with id {} not found!", group_id)));
    };

    // User must be owner of group or admin

    if !group.is_owner(login_id) && !is_admin_user(login_id, state).await {
        return Err(AppError::forbidden("No permissions to get sensor group info!"));
    }

    Ok(group)
}

#[utoipa::path(
    get,
    path = "/api/sensor_groups/list",
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Return list of accessible sensor groups.", body = Vec<ShortGroupInfo>),
    ),
    security(("JWT" = [])),
)]
#[get("/sensor_groups/list")]
async fn list_groups_handler(
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Groups are never public and are only visible by their owners/admins!

    let login_id = policy::require_login(jwt.user_id, &state).await?;
    let is_admin = is_admin_user(login_id, &state).await;

    // Fetch all sensor group overviews

    let all_groups = sensor_group_db::get_group_overview(&state).await?;
    let mut filtered: Vec<ShortGroupInfo> = Vec::new();

    for group in all_groups {
        let Some(fg) = cache::request_group(group.id, &state).await else {
            continue;
        };

        if fg.is_owner(login_id) || is_admin {
            filtered.push(group);
        }
    }

    main_hdl::json_ok(&filtered)
}

#[utoipa::path(
    get,
    path = "/api/sensor_groups/{id}/info",
    tag = COMMON_TAG,
    params( ("id" = String, Path, description = "The uuid of the sensor group", example = json!(Uuid::new_v4().to_string()))),
    responses(
        (status = 200, description= "Detailed information about the specified sensor group.", body = SensorGroupInfo),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is neither owner of the sensor group nor admin."),
        (status = 404, description= "Returns a not found error if the sensor group does not exist."),
    ),
    security(("JWT" = [])),
)]
#[get("/sensor_groups/{id}/info")]
async fn get_group_info_handler(
    path: web::Path<Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let group_id = path.into_inner();

    // Validate management access permissions for requested group

    let group = validate_group_management_access(jwt.user_id, group_id, &state).await;

    main_hdl::json_result(group)
}

/* ------------------------------------- Create / Edit / Delete ------------------------------------ */

#[utoipa::path(
    post,
    path = "/api/sensor_groups/create",
    request_body(
        content_type = "application/json",
        content = CreateSensorGroupRequest,
        description = "Description of the sensor group to create.",
        example = json!({"name":"MySensorGroup","description":"This is my first sensor group.","columns":[{"name":"count","val_type":"INT","val_unit":"number","val_ingest":"INCREMENTAL"},{"name":"temperature","val_type":"FLOAT","val_unit":"celsius","val_ingest":"LITERAL"}]}),
    ),
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Sensor group id (uuid) of the newly registered sensor group.", body = GenericUuidResponse),
        (status = 400, description= "Returns a bad request error if the columns are invalid."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 500, description= "Returns an error if the sensor group couldn't be created."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensor_groups/create")]
async fn create_sensor_group_handler(
    body: web::Json<CreateSensorGroupRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = policy::require_login(jwt.user_id, &state).await?;

    // Groups do not need to have a sensor and can be created empty to add sensors later!

    let result = create_group(body.into_inner(), Some(user_id), &state).await;
    main_hdl::json_result(result)
}

#[utoipa::path(
    post,
    path = "/api/sensor_groups/{id}/edit",
    request_body(
        content_type = "application/json",
        content = EditSensorGroupRequest,
        description = "Description of the sensor group. The columns are optional and apply to all sensors of the group: existing columns are referenced via prev_name and keep their data, entries without prev_name are added, unreferenced columns are deleted. In the example, 'count' is renamed, 'temperature' converted from FLOAT to INT (values are rounded, requires force_conversion) and 'humidity' added.",
        example = json!({"name":"MySensorGroupEdit","description":"This is my first sensor group edit.","columns":[{"prev_name":"count","name":"visitors","val_type":"INT","val_unit":"number","val_ingest":"INCREMENTAL"},{"prev_name":"temperature","name":"temperature","val_type":"INT","val_unit":"celsius","val_ingest":"LITERAL","force_conversion":true},{"name":"humidity","val_type":"FLOAT","val_unit":"percent","val_ingest":"LITERAL"}]}),
    ),
    params( ("id" = String, Path, description = "The uuid of the sensor group", example = json!(Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the edit was successful."),
        (status = 400, description= "Returns a bad request error if the columns are invalid or values can't be converted to a changed column type."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is neither owner of the sensor group nor admin."),
        (status = 404, description= "Returns a not found error if the sensor group does not exist."),
        (status = 500, description= "Returns an error if the sensor group couldn't be edited."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensor_groups/{id}/edit")]
async fn edit_sensor_group_handler(
    path: web::Path<Uuid>,
    body: web::Json<EditSensorGroupRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let group_id = path.into_inner();

    // Validate management access permissions for requested group

    let group = validate_group_management_access(jwt.user_id, group_id, &state).await?;

    edit_group(group.id, body.into_inner(), &state).await?;
    Ok(main_hdl::no_content())
}

#[utoipa::path(
    delete,
    path = "/api/sensor_groups/{id}/delete",
    params( ("id" = Uuid, Path, description = "The uuid of the sensor group", example = json!(Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the deletion was successful."),
        (status = 400, description= "Returns a bad request error if the sensor group still has members."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user is neither owner of the sensor group nor admin."),
        (status = 404, description= "Returns a not found error if the sensor group does not exist."),
        (status = 500, description= "Returns an error if the sensor group couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/sensor_groups/{id}/delete")]
async fn delete_sensor_group_handler(
    path: web::Path<Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let group_id = path.into_inner();

    // Validate management access permissions for requested group

    let group = validate_group_management_access(jwt.user_id, group_id, &state).await?;

    delete_group(group.id, &state).await?;
    Ok(main_hdl::no_content())
}

/* ------------------------------------------- Membership ------------------------------------------ */

#[utoipa::path(
    post,
    path = "/api/sensor_groups/{id}/members/add",
    tag = COMMON_TAG,
    request_body(
        content = AddSensorToGroupRequest,
        description = "The information of the existing sensor to add to the specified group and how to handle existing data in the current sensor.",
    ),
    responses(
        (status = 204, description = "Returns NO_CONTENT if the sensor was successfully added to the group."),
        (status = 400, description = "Returns a bad request error if the sensor already is in a group, still has data without a migration mode, or its schema doesn't match the group for migration."),
        (status = 401, description = "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description = "Returns a forbidden error if the user is neither owner of the sensor group nor admin (members/add: or has no edit permission for the sensor)."),
        (status = 404, description = "Returns a not found error if the sensor group or the sensor does not exist."),
        (status = 500, description = "Returns an error if the sensor couldn't be assigned."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensor_groups/{id}/members/add")]
async fn add_group_member_handler(
    path: web::Path<Uuid>,
    body: web::Json<AddSensorToGroupRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = jwt.user_id;
    let group_id = path.into_inner();

    // Validate management access permissions for requested group

    let group = validate_group_management_access(user_id, group_id, &state).await?;

    let add_req = body.into_inner();

    // Verify user has EDIT rights of the sensor to add to the group

    policy::require_sensor_permission(user_id, add_req.sensor_id, UserSensorPerm::Edit, &state).await?;

    add_sensor_to_group(add_req, group.id, &state).await?;
    Ok(main_hdl::no_content())
}

// TODO: Later if we allow sensor schema edits we can also allow removing a sensor from a group!

#[utoipa::path(
    post,
    path = "/api/sensor_groups/{id}/members/create",
    tag = COMMON_TAG,
    request_body(
        content = CreateGroupMemberRequest,
        description = "The sensor information to create a new group member with. This function is mainly a shortcut to avoid calling sensor/create and group/add separatly.",
    ),
    responses(
        (status = 200, description = "Returns the uuid of the newly created sensor if it was successfully created and added to the group.", body = GenericUuidResponse),
        (status = 400, description = "Returns a bad request error if the storage params are invalid."),
        (status = 401, description = "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description = "Returns a forbidden error if the user is neither owner of the sensor group nor admin (members/add: or has no edit permission for the sensor)."),
        (status = 404, description = "Returns a not found error if the sensor group does not exist."),
        (status = 500, description = "Returns an error if the sensor couldn't be created or added to the group."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensor_groups/{id}/members/create")]
async fn create_group_member_handler(
    path: web::Path<Uuid>,
    body: web::Json<CreateGroupMemberRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = jwt.user_id;
    let group_id = path.into_inner();

    // Validate management access permissions for requested group

    let group = validate_group_management_access(user_id, group_id, &state).await?;

    // Step 1: Create sensor

    let create_req = body.into_inner();
    let sensor_req = CreateSensorRequest {
        name: create_req.sensor_name,
        position: create_req.position,
        description: create_req.description,
        permissions: create_req.permissions,
        columns: group.columns, // Use column information from the group
        storage: create_req.storage,
    };

    let sensor_resp = create_sensor(sensor_req, user_id, &state).await?;
    let sensor_id = Uuid::parse_str(&sensor_resp.uuid).unwrap();

    // Step 2: Add sensor to group

    let add_req = AddSensorToGroupRequest {
        sensor_id,
        data_migration: Some(AddSensorToGroupDataMigrationMode::PURGE),
    };

    if let Err(err) = add_sensor_to_group(add_req, group.id, &state).await {
        let _ = delete_sensor(sensor_id, &state).await;
        return Err(err.into());
    }

    main_hdl::json_ok(&sensor_resp)
}

/* --------------------------------------------- Tests --------------------------------------------- */

#[cfg(test)]
mod tests {
    use crate::database::models::db_structs::SanitizedString;
    use crate::database::models::role::ROLE_SYSTEM_ADMIN;
    use crate::database::models::sensor::{ColumnIngest, ColumnType, SensorColumn};
    use crate::database::models::sensor_group::{SensorGroupInfo, ShortGroupInfo, GROUP_SENSOR_COL_NAME};
    use crate::database::{data_db, role_db, sensor_db};
    use crate::features::cache;
    use crate::features::sensor_data_storage::{SensorDataStorageCfg, SensorDataStorageType};
    use crate::handler::models::requests::{AddSensorToGroupDataMigrationMode, AddSensorToGroupRequest, CreateGroupMemberRequest, CreateSensorGroupRequest, CreateSensorRequest, DataLoadRequestParams, EditSensorColumn, EditSensorGroupRequest};
    use crate::handler::models::responses::{GenericUuidResponse};
    use crate::state::AppState;
    use crate::test::auth::tests::login;
    use crate::test::sensors::tests::{assert_columns, assert_rows_kept, create_test_sensors_new, keep_col, load_data, new_col, rename_col, TestSensorNew};
    use crate::test::users::tests::{ANNE, JOHN};
    use crate::test::utils::tests::{create_test_app, execute_request, test_invalid_auth};
    use actix_http::body::BoxBody;
    use actix_http::{Method, Request, StatusCode};
    use actix_web::dev::{Service, ServiceResponse};
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use uuid::Uuid;

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_list_sensors_groups(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        test_invalid_auth(
            "/api/sensor_groups/list",
            Method::GET,
            None::<Value>,
            &state,
            &app,
        ).await;

        // --- List sensor groups for John - should succeed and return correct group ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            "/api/sensor_groups/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let groups: Vec<ShortGroupInfo> = serde_json::from_value(body).unwrap();

        assert!(!groups.is_empty());

        let john_group = groups.get(0).unwrap();

        assert!(groups.len() == 1 && john_group.id == test_group_john.id);
        assert_eq!(john_group.name, test_group_john.name);

        // --- List sensor groups for Anne - should succeed but empty ---

        let token = login(&ANNE, &state).await;

        let body = execute_request(
            "/api/sensor_groups/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let groups: Vec<ShortGroupInfo> = serde_json::from_value(body).unwrap();

        assert!(groups.is_empty());

        // --- List sensors of Anne (Admin) - should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let body = execute_request(
            "/api/sensor_groups/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let groups: Vec<ShortGroupInfo> = serde_json::from_value(body).unwrap();

        assert!(groups.len() == 1 && john_group.id == test_group_john.id);
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_get_sensor_group_info(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        test_invalid_auth(
            &format!("/api/sensor_groups/{}/info", test_group_john.id),
            Method::GET,
            None::<Value>,
            &state,
            &app,
        ).await;

        // --- Get sensor info with correct login - should succeed and deliver correct vals ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            &format!("/api/sensor_groups/{}/info", test_group_john.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let res: SensorGroupInfo = serde_json::from_value(body).unwrap();

        assert_eq!(res.id, test_group_john.id);
        assert_eq!(res.name, test_group_john.name);
        assert_eq!(res.description, test_group_john.description);
        assert_eq!(res.columns, test_group_john.cols);

        let mut expected_members: Vec<Uuid> = test_group_john.members
            .iter()
            .map(|s| s.id)
            .collect();
        expected_members.sort();

        let mut actual_members = res.members.clone();
        actual_members.sort();

        assert_eq!(actual_members, expected_members);

        // --- Get sensor info with Anne who is not group owner - should fail ---

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/info", test_group_john.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // --- Get sensor info with Anne (Admin) - should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/info", test_group_john.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        // --- Try to get group info for a non-existing group - should fail ---

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/info", Uuid::new_v4()),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_create_sensor_group(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        let create_req = CreateSensorGroupRequest {
            name: "mynewgroup".to_string(),
            description: Some("A description".to_string()),
            columns: test_group_john.cols.clone(),
        };

        test_invalid_auth(
            "/api/sensor_groups/create",
            Method::POST,
            Some(create_req.clone()),
            &state,
            &app,
        ).await;

        // Create a valid group with a user -- Should succeed and create group with correct data

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            "/api/sensor_groups/create",
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();
        let group_id = Uuid::parse_str(&resp.uuid).unwrap();

        let created_group = cache::request_group(group_id, &state).await.unwrap();
        assert_eq!(created_group.name, create_req.name);
        assert_eq!(created_group.description, create_req.description);
        assert_eq!(created_group.columns, create_req.columns);
        assert_eq!(created_group.owner.unwrap(), JOHN.id);

        // Create same group again -- Should fail

        let _ = execute_request(
            "/api/sensor_groups/create",
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        ).await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_edit_sensor_group(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let mut test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        let edit_req = EditSensorGroupRequest {
            name: "mynewname2".to_string(),
            description: Some("Another description that is different now!".to_string()),
            columns: None,
        };

        test_invalid_auth(
            &format!("/api/sensor_groups/{}/edit", test_group_john.id),
            Method::POST,
            Some(edit_req.clone()),
            &state,
            &app,
        ).await;

        // Edit own sensor group -- Should succeed and deliver correct, changed res

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/edit", test_group_john.id),
            Method::POST,
            None,
            Some(edit_req.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        let edited_group = cache::request_group(test_group_john.id, &state).await.unwrap();

        assert_eq!(edited_group.name, edit_req.name);
        assert_eq!(edited_group.description, edit_req.description);

        // Edit Johns group with Anne -- Should fail

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/edit", test_group_john.id),
            Method::POST,
            None,
            Some(edit_req.clone()),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // Edit Johns group with Anne (Admin) - should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/edit", test_group_john.id),
            Method::POST,
            None,
            Some(edit_req.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        // Edit non-existing sensor -- should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/edit", Uuid::new_v4()),
            Method::POST,
            None,
            Some(edit_req.clone()),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // -------------------------------------- Column edits -------------------------------------
        // The column edit itself is tested with sensors (same implementation), only the group specifics are
        // tested here: Group table and schema, member caches and data, ingest and incremental ingest in group mode.

        // Sends a column edit request for the group and checks the response status.
        // On success, the edited columns must be applied and are returned.
        async fn edit_group_columns(group_id: Uuid, columns: Vec<EditSensorColumn>, status: StatusCode, token: &str, state: &AppState,
                                    app: &impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>) -> Vec<SensorColumn> {
            let expected: Vec<SensorColumn> = columns.iter().map(|c| c.column.clone()).collect();

            let request = EditSensorGroupRequest {
                name: "ColumnsEdited".to_string(),
                description: None,
                columns: Some(columns),
            };

            let _ = execute_request(
                &format!("/api/sensor_groups/{}/edit", group_id),
                Method::POST,
                None,
                Some(request),
                Some(token.to_string()),
                status,
                app,
            ).await;

            if status == StatusCode::NO_CONTENT {
                assert_columns(group_id, true, &expected, state).await;
            }

            expected
        }

        // Sends a column edit (without type changes) and checks for every member that no data is lost
        async fn assert_group_edit_keeps_data(group_id: Uuid, members: &[Uuid], columns: Vec<EditSensorColumn>, token: &str, state: &AppState,
                                              app: &impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>) -> Vec<SensorColumn> {
            let mut before = Vec::new();

            for member in members {
                before.push(load_data(*member, state).await);
            }

            let expected = edit_group_columns(group_id, columns.clone(), StatusCode::NO_CONTENT, token, state, app).await;

            for (member, member_before) in members.iter().zip(before.iter()) {
                assert_rows_kept(member_before, &load_data(*member, state).await, &columns);
            }

            expected
        }

        let token = login(&JOHN, &state).await;

        // Two more members with different amounts of data (John's sensor has none)

        let default_storage = SensorDataStorageCfg {
            variant: SensorDataStorageType::Default,
            params: None,
        };

        let mut member_a = test_group_john.add_dummy_sensor_with_data(3, default_storage.clone(), &state).await;
        let mut member_b = test_group_john.add_dummy_sensor_with_data(5, default_storage, &state).await;

        let members: Vec<Uuid> = test_group_john.members.iter().map(|m| m.id).collect();

        // --- Rename, delete and add (incremental) columns of own group as john - Should succeed and keep data ---

        let [int, float, string, _string2]: [SensorColumn; 4] = test_group_john.cols.clone().try_into().unwrap();

        let columns = vec![
            rename_col(&int, "colRenamed"),
            keep_col(&float),
            keep_col(&string),
            new_col("colIncr", ColumnType::INT, ColumnIngest::INCREMENTAL),
        ]; // string2 is deleted

        let expected = assert_group_edit_keeps_data(test_group_john.id, &members, columns, &token, &state, &app).await;

        // Ingest via members alternately, each member must only increment its own values (colIncr)

        member_a.columns = expected.clone();
        member_b.columns = expected.clone();

        for (member, index) in [(&member_a, 10), (&member_b, 20), (&member_a, 11), (&member_b, 21)] {
            member.add_incrementing_sensor_data_raw(1, index, 0, false, &state).await;
        }

        let data_a = load_data(member_a.id, &state).await;
        let data_b = load_data(member_b.id, &state).await;

        assert_eq!(data_a.len(), 5);
        assert_eq!(data_b.len(), 7);

        assert_eq!(data_a[3]["colRenamed"], json!(10)); // Ingested into the renamed column
        assert_eq!([&data_a[3]["colIncr"], &data_a[4]["colIncr"]], [&json!(10), &json!(21)]);
        assert_eq!([&data_b[5]["colIncr"], &data_b[6]["colIncr"]], [&json!(20), &json!(41)]);

        // --- Rename incremental column of own group as john - Should succeed and keep incrementing per member ---

        let [c0, c1, c2, c3]: [SensorColumn; 4] = expected.try_into().unwrap();

        let columns = vec![keep_col(&c0), keep_col(&c1), keep_col(&c2), rename_col(&c3, "colIncrRenamed")];

        let expected = assert_group_edit_keeps_data(test_group_john.id, &members, columns, &token, &state, &app).await;

        member_a.columns = expected.clone();
        member_b.columns = expected.clone();

        for (member, index) in [(&member_a, 12), (&member_b, 22)] {
            member.add_incrementing_sensor_data_raw(1, index, 0, false, &state).await;
        }

        assert_eq!(load_data(member_a.id, &state).await[5]["colIncrRenamed"], json!(33));
        assert_eq!(load_data(member_b.id, &state).await[7]["colIncrRenamed"], json!(63));

        // --- Invalid column edits of own group as john - Should fail without any changes ---

        // Rename to the sensor identifier column of group data tables
        let mut reserved: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();
        reserved[0].column.name = SanitizedString(GROUP_SENSOR_COL_NAME.to_string());

        // Strict STRING -> INT conversion of non-numeric values (fails within the DB transaction)
        let mut not_convertible: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();
        not_convertible[2].column.val_type = ColumnType::INT;

        for columns in [reserved, not_convertible] {
            edit_group_columns(test_group_john.id, columns, StatusCode::BAD_REQUEST, &token, &state, &app).await;
        }

        assert_columns(test_group_john.id, true, &expected, &state).await;
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_delete_sensor_group(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        test_invalid_auth(
            &format!("/api/sensor_groups/{}/delete", test_group_john.id),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        ).await;

        // Delete non-existing sensor -- should fail

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", Uuid::new_v4()),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // Delete Johns sensor group with Anne -- should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", test_group_john.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // Delete Johns sensor group with Anne (admin) -- should fail since sensor still has members

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", test_group_john.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        ).await;

        // Delete sensor members from group

        for member in test_group_john.members {
            sensor_db::delete_sensor(member.id, &state).await.unwrap();
        }

        // Delete Johns sensor group with Anne (admin) -- should succeed now and really delete group

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", test_group_john.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        let deleted_group = cache::request_group(test_group_john.id, &state).await;
        assert!(deleted_group.is_none());

        // Delete same group again -- should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", test_group_john.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // Re-create group and try to delete it again correctly, with John (owner)

        let token = login(&JOHN, &state).await;

        let create_req = CreateSensorGroupRequest {
            name: "mynewgroup".to_string(),
            description: Some("A description".to_string()),
            columns: test_group_john.cols.clone(),
        };

        let body = execute_request(
            "/api/sensor_groups/create",
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();
        let group_id = Uuid::parse_str(&resp.uuid).unwrap();

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/delete", group_id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        let deleted_group = cache::request_group(group_id, &state).await;
        assert!(deleted_group.is_none());
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_add_sensor_to_group(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        let add_req = AddSensorToGroupRequest {
            sensor_id: test_sensors.annes_sensor.id,
            data_migration: None
        };

        test_invalid_auth(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            Some(add_req.clone()),
            &state,
            &app,
        ).await;

        // Add existing sensor to group as John who has no sensor rights to do that -- should fail

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // Add non-existing sensor to group -- should fail

        let invalid_sens_req = AddSensorToGroupRequest {
            sensor_id: Uuid::new_v4(),
            data_migration: None
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(invalid_sens_req),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // Add existing sensor to non-existing group -- should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", Uuid::new_v4()),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // Add existing own sensor to non-own group as Anne -- should fail

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // Add existing own sensor (with existing data and no purge flag) to non-own group as Anne (admin) -- should fail

        let anne_sensor_data = test_sensors.annes_sensor.add_incrementing_sensor_data_raw(10, 0, 0, false, &state).await;

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        ).await;

        // Add existing own sensor to non-own group as Anne (admin) with migrate -- should succeed

        let add_req = AddSensorToGroupRequest {
            sensor_id: test_sensors.annes_sensor.id,
            data_migration: Some(AddSensorToGroupDataMigrationMode::MIGRATE)
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        let sensor = cache::request_sensor(add_req.sensor_id, &state).await.unwrap();
        assert_eq!(sensor.group_id.unwrap().to_string(), test_group_john.id.to_string());

        let anne_group_data = data_db::get_data(add_req.sensor_id, DataLoadRequestParams::default_asc(), &state).await.unwrap();

        // Check that all data was migrated correctly: same amount of rows, and for every row all
        // column values match (both sides are already ordered ascending by timestamp - anne_sensor_data
        // reflects insertion order, anne_group_data was queried with default_asc()).

        let migrated_rows = anne_group_data.as_array().unwrap();
        assert_eq!(migrated_rows.len(), anne_sensor_data.len());

        for (raw, migrated) in anne_sensor_data.iter().zip(migrated_rows.iter()) {
            let raw_obj = raw.as_object().unwrap();
            let migrated_obj = migrated.as_object().unwrap();

            for col in test_sensors.annes_sensor.columns.iter() {
                let raw_val = raw_obj.get(col.name.0.as_str()).unwrap();
                let migrated_val = migrated_obj.get(col.name.0.as_str()).unwrap();

                match col.val_type {
                    ColumnType::INT => assert_eq!(migrated_val.as_i64(), raw_val.as_i64()),
                    ColumnType::FLOAT => assert_eq!(migrated_val.as_f64(), raw_val.as_f64()),
                    ColumnType::STRING => assert_eq!(migrated_val.as_str(), raw_val.as_str()),
                }
            }
        }

        // Add same sensor to group again -- should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(add_req.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        ).await;

        // Add own (newly created) sensor to own group with data and different schema -- should fail

        let sensor_create_req = CreateSensorRequest {
            name: "mynewsensortest".to_string(),
            position: None,
            description: None,
            permissions: vec![],
            columns: vec![
                SensorColumn {
                    name: SanitizedString("newCol".to_string()),
                    val_type: ColumnType::INT,
                    val_unit: "unit_1".to_string(),
                    val_ingest: ColumnIngest::INCREMENTAL,
                },
            ],
            storage: SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: None,
            },
        };

        let body = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(sensor_create_req.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();
        let new_sensor_id = Uuid::parse_str(&resp.uuid).unwrap();

        let test_sens= TestSensorNew::from_create_req(Some(JOHN.id), new_sensor_id, sensor_create_req);
        test_sens.add_incrementing_sensor_data_raw(10, 0, 0, false, &state).await;

        // Migrate mode while data exists -- Should fail

        let own_sens_req = AddSensorToGroupRequest {
            sensor_id: new_sensor_id,
            data_migration: Some(AddSensorToGroupDataMigrationMode::MIGRATE)
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(own_sens_req.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        ).await;

        // Repeat with no given migration mode -- Should fail

        let own_sens_req = AddSensorToGroupRequest {
            sensor_id: new_sensor_id,
            data_migration: None
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(own_sens_req.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        ).await;

        // Repeat with Purge mode -- Should succeed

        let own_sens_req = AddSensorToGroupRequest {
            sensor_id: new_sensor_id,
            data_migration: Some(AddSensorToGroupDataMigrationMode::PURGE)
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(own_sens_req.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        // Verify that added sensor now has correct schema (of group) and no more data

        let new_sensor_added = cache::request_sensor(own_sens_req.sensor_id, &state).await.unwrap();
        assert_eq!(new_sensor_added.columns, test_group_john.cols);
        assert_eq!(new_sensor_added.group_id.unwrap(), test_group_john.id);
        assert!(data_db::get_data(new_sensor_added.id, DataLoadRequestParams::default(), &state).await.unwrap().as_array().unwrap().is_empty()); // Ensure data is deleted

        // Add not-own sensor to own group as admin -- should succeed

        let token = login(&JOHN, &state).await;

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let not_own_sens_req = AddSensorToGroupRequest {
            sensor_id: test_sensors.inaccessible.id,
            data_migration: None
        };

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", test_group_john.id),
            Method::POST,
            None,
            Some(not_own_sens_req.clone()),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        // -----------------------------------------------------------------------------------------
        // Migrate sensor with incremental columns into a group with existing data of another member -- should
        // succeed, keep the already accumulated values unchanged and continue accumulating afterward

        let inc_create_req = CreateSensorRequest {
            name: "MyIncrementalSensor".to_string(),
            position: None,
            description: None,
            permissions: vec![],
            columns: vec![
                SensorColumn {
                    name: SanitizedString("col1".to_string()),
                    val_type: ColumnType::INT,
                    val_unit: "unit_1".to_string(),
                    val_ingest: ColumnIngest::INCREMENTAL,
                },
                SensorColumn {
                    name: SanitizedString("col2".to_string()),
                    val_type: ColumnType::FLOAT,
                    val_unit: "unit_2".to_string(),
                    val_ingest: ColumnIngest::INCREMENTAL,
                },
                SensorColumn {
                    name: SanitizedString("col3".to_string()),
                    val_type: ColumnType::STRING,
                    val_unit: "unit_3".to_string(),
                    val_ingest: ColumnIngest::INCREMENTAL,
                },
                SensorColumn {
                    name: SanitizedString("col4".to_string()),
                    val_type: ColumnType::INT,
                    val_unit: "unit_4".to_string(),
                    val_ingest: ColumnIngest::LITERAL,
                },
            ],
            storage: SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: None,
            },
        };

        // Group with an existing member that already contains data

        let resp = sensor_db::create_sensor(inc_create_req.clone(), Some(JOHN.id), &state).await.unwrap();
        let inc_member = TestSensorNew::from_create_req(Some(JOHN.id), Uuid::parse_str(&resp.uuid).unwrap(), inc_create_req.clone());
        let inc_group = inc_member.create_and_add_to_matching_group(&state).await;
        inc_member.add_incrementing_sensor_data_raw(10, 0, 0, false, &state).await;

        let inc_member_data = data_db::get_data(inc_member.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();

        // Non-grouped sensor with data to migrate

        let mut inc_sensor_req = inc_create_req.clone();
        inc_sensor_req.name = "MyIncrementalSensor2".to_string();

        let resp = sensor_db::create_sensor(inc_sensor_req.clone(), Some(JOHN.id), &state).await.unwrap();
        let inc_sensor = TestSensorNew::from_create_req(Some(JOHN.id), Uuid::parse_str(&resp.uuid).unwrap(), inc_sensor_req);
        inc_sensor.add_incrementing_sensor_data_raw(10, 0, 0, false, &state).await;

        let inc_sensor_data = data_db::get_data(inc_sensor.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();

        // Now add sensor to existing group -- Should succeed and migrate data

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", inc_group.id),
            Method::POST,
            None,
            Some(AddSensorToGroupRequest {
                sensor_id: inc_sensor.id,
                data_migration: Some(AddSensorToGroupDataMigrationMode::MIGRATE)
            }),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        // Migrated values must match exactly, data of the other member must remain untouched

        assert_eq!(data_db::get_data(inc_sensor.id, DataLoadRequestParams::default_asc(), &state).await.unwrap(), inc_sensor_data);
        assert_eq!(data_db::get_data(inc_member.id, DataLoadRequestParams::default_asc(), &state).await.unwrap(), inc_member_data);

        // New tuple must be accumulated on top of the last migrated tuple

        let payloads = inc_sensor.add_incrementing_sensor_data_raw(1, 10, 0, false, &state).await;
        let payload = payloads[0].as_object().unwrap();

        let inc_group_data = data_db::get_data(inc_sensor.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();
        let elms = inc_group_data.as_array().unwrap();
        assert_eq!(elms.len(), 11);

        let prev = elms[9].as_object().unwrap();
        let last = elms[10].as_object().unwrap();

        assert_eq!(last["col1"].as_i64().unwrap(), prev["col1"].as_i64().unwrap() + payload["col1"].as_i64().unwrap());
        assert_eq!(last["col2"].as_f64().unwrap(), prev["col2"].as_f64().unwrap() + payload["col2"].as_f64().unwrap());
        assert_eq!(last["col3"].as_str().unwrap(), format!("{}{}", prev["col3"].as_str().unwrap(), payload["col3"].as_str().unwrap()));
        assert_eq!(last["col4"].as_i64().unwrap(), payload["col4"].as_i64().unwrap()); // Literal, stays as ingested

        // -----------------------------------------------------------------------------------------
        // Migrate ring buffer sensor into a group with another ring buffer member -- should succeed and
        // only apply the storage mode to the tuples of the migrated sensor

        let mut rb_group = test_group_john.clone();
        let rb_member = rb_group.add_dummy_sensor_with_data(20, SensorDataStorageCfg {
            variant: SensorDataStorageType::RingBufferCount,
            params: json!({"count": 10}).as_object().cloned(),
        }, &state).await;

        let rb_sensor_req = CreateSensorRequest {
            name: "MyRingBufferSensor".to_string(),
            position: None,
            description: None,
            permissions: vec![],
            columns: test_group_john.cols.clone(),
            storage: SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 5}).as_object().cloned(),
            },
        };

        let resp = sensor_db::create_sensor(rb_sensor_req.clone(), Some(JOHN.id), &state).await.unwrap();
        let rb_sensor = TestSensorNew::from_create_req(Some(JOHN.id), Uuid::parse_str(&resp.uuid).unwrap(), rb_sensor_req);
        rb_sensor.add_incrementing_sensor_data_raw(10, 0, 0, false, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/add", rb_group.id),
            Method::POST,
            None,
            Some(AddSensorToGroupRequest {
                sensor_id: rb_sensor.id,
                data_migration: Some(AddSensorToGroupDataMigrationMode::MIGRATE)
            }),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        ).await;

        // Migrated sensor keeps its limit, other members keep all of their tuples

        let rb_sensor_data = data_db::get_data(rb_sensor.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();
        assert_eq!(rb_sensor_data.as_array().unwrap().len(), 5);

        let rb_member_data = data_db::get_data(rb_member.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();
        assert_eq!(rb_member_data.as_array().unwrap().len(), 10);

        let anne_data = data_db::get_data(test_sensors.annes_sensor.id, DataLoadRequestParams::default_asc(), &state).await.unwrap();
        assert_eq!(anne_data.as_array().unwrap().len(), anne_sensor_data.len());
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_create_group_member(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;
        let test_sensors = create_test_sensors_new(&state).await;
        let test_group_john = test_sensors.johns_sensor.create_and_add_to_matching_group(&state).await;

        let create_req = CreateGroupMemberRequest {
            sensor_name: "MyNewGroupMemberSensor".to_string(),
            position: None,
            description: Some("A test".to_string()),
            permissions: vec![],
            storage: SensorDataStorageCfg { variant: SensorDataStorageType::Default, params: None },
        };

        test_invalid_auth(
            &format!("/api/sensor_groups/{}/members/create", test_group_john.id),
            Method::POST,
            Some(create_req.clone()),
            &state,
            &app,
        ).await;

        // Create group member for non-existing group - should fail

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/create", Uuid::new_v4()),
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        ).await;

        // Create group member for group where we are not owner - should fail

        let _ = execute_request(
            &format!("/api/sensor_groups/{}/members/create", test_group_john.id),
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        ).await;

        // Create group member for our own group - should succeed

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            &format!("/api/sensor_groups/{}/members/create", test_group_john.id),
            Method::POST,
            None,
            Some(create_req.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        ).await;

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();
        let sensor_id = Uuid::parse_str(&resp.uuid).unwrap();

        // Validate that sensor schema is correct and belongs to group

        let new_sensor_added = cache::request_sensor(sensor_id, &state).await.unwrap();
        assert_eq!(new_sensor_added.name, new_sensor_added.name);
        assert_eq!(new_sensor_added.description, new_sensor_added.description);
        assert_eq!(new_sensor_added.position, new_sensor_added.position);
        assert_eq!(new_sensor_added.columns, test_group_john.cols);
        assert_eq!(new_sensor_added.group_id.unwrap(), test_group_john.id);
        assert!(data_db::get_data(new_sensor_added.id, DataLoadRequestParams::default(), &state).await.unwrap().as_array().unwrap().is_empty());
    }
}