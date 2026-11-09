use crate::authentication::jwt_auth;
use crate::database::models::api_key::ApiKey;
use crate::database::models::data_chain::DataChain;
use crate::database::models::db_structs::DBOperation;
use crate::database::models::sensor::ShortSensorInfo;
use crate::database::sensor_db::{create_sensor, delete_sensor, edit_sensor, get_sensor_overview};
use crate::database::{data_chain_db, sensor_db};
use crate::features::cache;
use crate::features::user_sens_perm::UserSensorPerm;
use crate::handler::models::requests::{
    CreateApiKeyRequest, CreateSensorRequest, EditSensorRequest, SetDataChainRequest,
};
use crate::handler::models::responses::{GenericUuidResponse, SensorDetailResponse};
use crate::handler::{main_hdl, policy};
use crate::state::AppState;
use crate::utils::AppError;
use actix_web::{delete, get, post, web, HttpResponse};

/* ------------------------------------------------ Sensors -------------------------------------------------- */

const COMMON_TAG: &str = "Sensors";

#[utoipa::path(
    get,
    path = "/api/sensors/list",
    tag = COMMON_TAG,
    responses(
        (status = 200, description= "Return list of accessible sensors.", body = Vec<ShortSensorInfo>),
    )
)]
#[get("/sensors/list")]
async fn list_sensors_handler(
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Extracts user id if login is valid or None (Guest)

    let login_id = policy::require_login(jwt.user_id, &data).await.ok();

    // Fetch all sensor overviews

    let all_sens = get_sensor_overview(&data).await?;

    // Filter sensors that the user or guest can access (INFO)
    // Might be quite expensive for many sensors in the system!

    let mut filtered: Vec<ShortSensorInfo> = Vec::new();

    for sensor in all_sens {
        let full_sensor = cache::request_sensor(sensor.id, &data).await;

        if full_sensor.is_none() {
            continue;
        }

        let perm =
            sensor_db::get_user_sensor_permissions(login_id, &full_sensor.unwrap(), &data).await;

        if perm.has(UserSensorPerm::Info) {
            filtered.push(sensor);
        }
    }

    main_hdl::json_ok(&filtered)
}

#[utoipa::path(
    get,
    path = "/api/sensors/{id}/info",
    tag = COMMON_TAG,
    params( ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))),
    responses(
        (status = 200, description= "Detailed information about the specified sensor.", body = SensorDetailResponse),
        (status = 401, description= "Returns an unauthorized error if guests have no access (no or invalid token)."),
        (status = 403, description= "Returns a forbidden error if the logged in user has no access."),
        (status = 404, description= "Returns a not found error if the sensor does not exist."),
        (status = 500, description= "Returns an error if the sensor info couldn't be retrieved."),
    )
)]
#[get("/sensors/{id}/info")]
async fn get_sensor_info_handler(
    path: web::Path<uuid::Uuid>,
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = jwt.user_id;
    let sensor_id = path.into_inner();

    // First checks, if sensor exists

    let mut sensor = match cache::request_sensor(sensor_id, &data).await {
        Some(sensor) => sensor,
        None => return Err(AppError::not_found(format!("Sensor with id {} not found!", sensor_id))),
    };

    // Extracts user id if login is valid or None (Guest)

    let login_id = policy::require_login(user_id, &data).await.ok();

    // Retrieve permission set of user for sensor

    let permissions = sensor_db::get_user_sensor_permissions(login_id, &sensor, &data).await;

    // Check if user is allowed to get sensor info

    if !permissions.has(UserSensorPerm::Info) {
        return Err(AppError::no_permission(login_id.is_some(), "No permissions to get sensor info!"));
    }

    // Purge sensitive data from sensor for users without edit permission

    if !permissions.has(UserSensorPerm::Edit) {
        sensor.permissions.clear()
    }

    // Retrieve api keys for user and sensor

    let api_keys = match user_id {
        Some(id) => sensor_db::get_api_keys(sensor_id, id, &data).await?,
        None => Vec::default(),
    };

    let res = SensorDetailResponse {
        sensor_info: sensor,
        user_permissions: permissions,
        api_keys,
    };

    main_hdl::json_ok(&res)
}

#[utoipa::path(
    post,
    path = "/api/sensors/create",
    request_body(
        content_type = "application/json",
        content = CreateSensorRequest,
        description = "Description of the sensor.",
        example = json!({"name":"MySensor","description":"This is my first sensor.","position":[50.68322,10.91858],"permissions":[{"role_id":"72122092-1154-4189-8dde-d72b663b55eb","operations":["INFO","READ","WRITE"]}],"columns":[{"name":"count","val_type":"INT","val_unit":"number","val_ingest":"INCREMENTAL"},{"name":"temperature","val_type":"FLOAT","val_unit":"celsius","val_ingest":"LITERAL"}], "storage": {"variant": "DEFAULT", "params": {}}}),
    ),
    tag = COMMON_TAG,
    responses(
        (status = 200, description = "Sensor id (uuid) of the newly registered sensor.", body = GenericUuidResponse),
        (status = 400, description= "Returns a bad request error if the columns or storage params are invalid."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 500, description= "Returns an error if the sensor couldn't be created."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensors/create")]
async fn create_sensor_handler(
    body: web::Json<CreateSensorRequest>,
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = policy::require_login(jwt.user_id, &data).await?;

    let result = create_sensor(body.into_inner(), Some(user_id), &data).await;

    main_hdl::json_result(result)
}

#[utoipa::path(
    post,
    path = "/api/sensors/{id}/edit",
    request_body(
        content_type = "application/json",
        content = EditSensorRequest,
        description = "Description of the sensor. The columns are optional (must be omitted for grouped sensors): existing columns are referenced via prev_name and keep their data, entries without prev_name are added, unreferenced columns are deleted. In the example, 'count' is renamed, 'temperature' converted from FLOAT to INT (values are rounded, requires force_conversion) and 'humidity' added.",
        example = json!({"name":"MySensor","description":"This is my first sensor.","position":[50.68322,10.91858],"permissions":[{"role_id":"72122092-1154-4189-8dde-d72b663b55eb","operations":["INFO","READ"]}],"columns":[{"prev_name":"count","name":"visitors","val_type":"INT","val_unit":"number","val_ingest":"INCREMENTAL"},{"prev_name":"temperature","name":"temperature","val_type":"INT","val_unit":"celsius","val_ingest":"LITERAL","force_conversion":true},{"name":"humidity","val_type":"FLOAT","val_unit":"percent","val_ingest":"LITERAL"}],"storage": {"variant": "DEFAULT", "params": {}}}),
    ),
    params( ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the edit was successful."),
        (status = 400, description= "Returns a bad request error if the columns or storage params are invalid."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user has no permission for the sensor."),
        (status = 404, description= "Returns a not found error if the sensor does not exist."),
        (status = 500, description= "Returns an error if the sensor couldn't be edited."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensors/{id}/edit")]
async fn edit_sensor_handler(
    path: web::Path<uuid::Uuid>,
    body: web::Json<EditSensorRequest>,
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let sensor_id = path.into_inner();

    policy::require_sensor_permission(jwt.user_id, sensor_id, UserSensorPerm::Edit, &data).await?;

    edit_sensor(sensor_id, body.into_inner(), &data).await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    delete,
    path = "/api/sensors/{id}/delete",
    params( ("id" = Uuid, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))),
    tag = COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the deletion was successful."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user has no permission for the sensor."),
        (status = 404, description= "Returns a not found error if the sensor does not exist."),
        (status = 500, description= "Returns an error if the sensor couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/sensors/{id}/delete")]
async fn delete_sensor_handler(
    path: web::Path<uuid::Uuid>,
    data: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let sensor_id = path.into_inner();

    policy::require_sensor_permission(jwt.user_id, sensor_id, UserSensorPerm::Delete, &data).await?;

    delete_sensor(sensor_id, &data).await?;

    Ok(main_hdl::no_content())
}

/* ---------------------------------------------------API Keys ---------------------------------------------------------------- */

const API_KEY_OPENAPI_COMMON_TAG: &str = "Sensors / API Key";

#[utoipa::path(
    post,
    path = "/api/sensors/{id}/api_key/create",
    params( ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))),
    request_body(
        content_type = "application/json",
        content = CreateApiKeyRequest,
        description = "Description of the api key.",
        example = json!({"name":"MyKey","operation":DBOperation::READ}),
    ),
    tag = API_KEY_OPENAPI_COMMON_TAG,
    responses(
        (status = 200, description = "Returns ok if the api key was created.", body = ApiKey),
        (status = 400, description= "Returns a bad request error if the operation is neither READ nor WRITE."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user has no permission to create the api key."),
        (status = 404, description= "Returns a not found error if the sensor does not exist."),
        (status = 500, description= "Returns an error if the api key couldn't be created."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensors/{id}/api_key/create")]
async fn create_sensor_api_key_handler(
    path: web::Path<uuid::Uuid>,
    body: web::Json<CreateApiKeyRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    // Api keys always belong to a user, guests can't create them
    let user_id = policy::require_login(jwt.user_id, &state).await?;
    let sensor_id = path.into_inner();

    match body.operation {
        DBOperation::READ => {
            policy::require_sensor_permission(
                Some(user_id),
                sensor_id,
                UserSensorPerm::ApiKeyRead,
                &state,
            )
            .await?
        }
        DBOperation::WRITE => {
            policy::require_sensor_permission(
                Some(user_id),
                sensor_id,
                UserSensorPerm::ApiKeyWrite,
                &state,
            )
            .await?
        }
        // Api keys can only be created for READ or WRITE
        _ => return Err(AppError::bad_request("Invalid api key operation!")),
    };

    let key_res =
        sensor_db::create_api_key(sensor_id, user_id, body.into_inner(), &state).await;

    main_hdl::json_result(key_res)
}

#[utoipa::path(
    delete,
    path = "/api/sensors/{id}/api_key/{key_id}/delete",
    params(
        ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string())),
        ("key_id" = String, Path, description = "The uuid of the key", example = json!(uuid::Uuid::new_v4().to_string()))
    ),
    tag = API_KEY_OPENAPI_COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the api key was deleted."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 403, description= "Returns a forbidden error if the user has no permission to delete the api key."),
        (status = 404, description= "Returns a not found error if the sensor or the api key does not exist, or the key belongs to another sensor."),
        (status = 500, description= "Returns an error if the api key couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/sensors/{id}/api_key/{key_id}/delete")]
async fn delete_sensor_api_key_handler(
    path: web::Path<(uuid::Uuid, uuid::Uuid)>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let user_id = jwt.user_id;

    let params = path.into_inner();

    let sensor_id = params.0;
    let key_id = params.1;

    let Some(key) = cache::request_api_key(key_id, &state).await else {
        return Err(AppError::not_found(format!("Api key with id {} not found!", key_id)));
    };

    // Permissions are checked on the sensor of the path, the key must belong to it (checked afterward)

    match key.operation {
        DBOperation::READ => {
            policy::require_sensor_permission(
                user_id,
                sensor_id,
                UserSensorPerm::ApiKeyRead,
                &state,
            )
            .await?
        }
        DBOperation::WRITE => {
            policy::require_sensor_permission(
                user_id,
                sensor_id,
                UserSensorPerm::ApiKeyWrite,
                &state,
            )
            .await?
        }
        _ => return Err(AppError::internal("Invalid api key operation!")),
    };

    if key.sensor_id != sensor_id {
        return Err(AppError::not_found(format!("Api key with id {} not found for sensor {}!", key_id, sensor_id)));
    }

    let mut con = state.db.begin().await?;

    sensor_db::delete_api_keys(vec![key.id], con.as_mut(), &state).await?;

    con.commit().await?;

    Ok(main_hdl::no_content())
}

/* ------------------------------------------------ Data chains -------------------------------------------------- */

const DATA_CHAIN_OPENAPI_COMMON_TAG: &str = "Sensors / Data Chain";

#[utoipa::path(
    get,
    path = "/api/sensors/{id}/data_chain/load",
    params(
        ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))
    ),
    tag = DATA_CHAIN_OPENAPI_COMMON_TAG,
    responses(
        (status = 200, description= "Returns the data chain of the sensor, empty if none is set.", body = DataChain),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
    ),
    security(("JWT" = [])),
)]
#[get("/sensors/{id}/data_chain/load")]
async fn load_data_chain_handler(
    path: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let sensor_id = path.into_inner();

    policy::require_login(jwt.user_id, &state).await?;

    let res = data_chain_db::load(sensor_id, &state.db.clone()).await;

    main_hdl::json_result(res)
}

#[utoipa::path(
    post,
    path = "/api/sensors/{id}/data_chain/set",
    params(
        ("id" = String, Path, description = "The uuid of the sensor", example = json!(uuid::Uuid::new_v4().to_string()))
    ),
    request_body(
        content_type = "application/json",
        content = SetDataChainRequest,
        description = "The data chain to set for the sensor, replaces an existing one.",
    ),
    tag = DATA_CHAIN_OPENAPI_COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the data chain was set."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 500, description= "Returns an error if the data chain couldn't be set."),
    ),
    security(("JWT" = [])),
)]
#[post("/sensors/{id}/data_chain/set")]
async fn set_data_chain_handler(
    path: web::Path<uuid::Uuid>,
    body: web::Json<SetDataChainRequest>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let sensor_id = path.into_inner();
    let req = body.into_inner();

    // This requires login TODO: ALSO REQUIRE EDIT PERMISSIONS FOR THE SENSOR!
    policy::require_login(jwt.user_id, &state).await?;

    data_chain_db::set(sensor_id, &req.chain, &state.db).await?;

    Ok(main_hdl::no_content())
}

#[utoipa::path(
    delete,
    path = "/api/sensors/{id}/data_chain/delete",
    params(
        ("id" = String, Path, description = "The uuid of the sensor whose data chain should be removed.", example = json!(uuid::Uuid::new_v4().to_string()))
    ),
    tag = DATA_CHAIN_OPENAPI_COMMON_TAG,
    responses(
        (status = 204, description = "Returns NO_CONTENT if the data chain was deleted."),
        (status = 401, description= "Returns an unauthorized error if no valid token was provided."),
        (status = 500, description= "Returns an error if the data chain couldn't be deleted."),
    ),
    security(("JWT" = [])),
)]
#[delete("/sensors/{id}/data_chain/delete")]
async fn delete_data_chain_handler(
    path: web::Path<uuid::Uuid>,
    state: web::Data<AppState>,
    jwt: jwt_auth::JwtMiddleware,
) -> Result<HttpResponse, AppError> {
    let sensor_id = path.into_inner();

    policy::require_login(jwt.user_id, &state).await?;

    data_chain_db::delete(sensor_id, &state.db).await?;

    Ok(main_hdl::no_content())
}

/* ------------------------------------------------ Tests ------------------------------------------------------------ */

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::database::models::db_structs::SanitizedString;
    use crate::database::models::role::{ROLE_SYSTEM_ADMIN, ROLE_SYSTEM_USER};
    use crate::database::models::sensor::{ColumnIngest, ColumnType, SensorColumn, TIME_COL_ALIAS, TIME_COL_NAME};
    use crate::database::{data_db, role_db};
    use crate::features::sensor_data_storage::{SensorDataStorageCfg, SensorDataStorageType};
    use crate::handler::models::requests::{EditSensorColumn, SensorDataIngestEntry, SensorPermissionRequest};
    use crate::test::auth::tests::login;
    use crate::test::roles::tests::TEST_SYS_ROLE;
    use crate::test::sensors::tests::{assert_columns, assert_rows_kept, create_test_api_keys, keep_col, load_data, new_col, rename_col, TestSensorNew, TestSensors};
    use crate::test::users::tests::{ANNE, JOHN};
    use crate::test::utils::tests::{create_test_app, execute_request, sensor_variant_tests, test_invalid_auth};
    use actix_http::body::BoxBody;
    use actix_http::{Method, Request};
    use actix_web::dev::{Service, ServiceResponse};
    use actix_web::http::StatusCode;
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use std::sync::Arc;
    use uuid::Uuid;

    sensor_variant_tests!(
        test_list_sensors, test_list_sensors_grouped => test_list_sensors_body,
        fixtures("users", "roles", "user_roles")
    );

    /// Checks that all required test sensors are listed, with the right owner and group
    async fn assert_listed(listed: &[ShortSensorInfo], required: &[&TestSensorNew], exact: bool, state: &AppState) {
        let present: Vec<&str> = listed.iter().map(|info| info.name.as_str()).collect();

        for test_sensor in required {
            let info = listed
                .iter()
                .find(|info| info.id == test_sensor.id)
                .unwrap_or_else(|| panic!("{} not in {present:?}", test_sensor.name));

            assert_eq!(info.owner_id, test_sensor.owner, "Wrong owner for sensor {}", info.name);

            // Whether the sensor is in a group depends on the test variant, the stored sensor knows
            let stored = cache::request_sensor(info.id, state)
                .await
                .expect("Listed sensor not found!");

            assert_eq!(
                info.group.as_ref().map(|g| g.id),
                stored.group_id,
                "Wrong group id for sensor {}",
                info.name
            );

            if let Some(group) = &info.group {
                assert_eq!(group.name, format!("{}_gp", test_sensor.name), "Wrong group name for sensor {}", info.name);
            }
        }

        if exact {
            let required_names: Vec<&str> = required.iter().map(|sensor| sensor.name.as_str()).collect();
            assert_eq!(listed.len(), required.len(), "Expected only {required_names:?}, got {present:?}");
        }
    }

    async fn test_list_sensors_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                    state: AppState, test_sens: TestSensors) {
        // --- List public sensors without login - should succeed ---

        let body = execute_request(
            "/api/sensors/list",
            Method::GET,
            None,
            None::<Value>,
            None,
            StatusCode::OK,
            &app,
        )
        .await;

        // Check, if we see only the public sensor
        let listed: Vec<ShortSensorInfo> = serde_json::from_value(body).expect("Failed to parse sensor list!");

        assert_listed(&listed, &[&test_sens.public], true, &state).await;

        // --- List sensors of John Doe with his login - should succeed ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            "/api/sensors/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if john sees the correct sensors

        let listed: Vec<ShortSensorInfo> = serde_json::from_value(body).expect("Failed to parse sensor list!");

        assert_listed(
            &listed,
            &[&test_sens.johns_sensor, &test_sens.annes_sensor, &test_sens.info_only, &test_sens.public],
            false,
            &state,
        )
        .await;

        // --- List sensors of Anne (admin) with her login - should succeed ---

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let token = login(&ANNE, &state).await;

        let body = execute_request(
            "/api/sensors/list",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if anne can see all sensors (is admin)

        let listed: Vec<ShortSensorInfo> = serde_json::from_value(body).expect("Failed to parse sensor list!");
        let all_sensors = test_sens.all();
        let required: Vec<&TestSensorNew> = all_sensors.iter().collect();

        assert_listed(&listed, &required, false, &state).await;
    }

    sensor_variant_tests!(
        test_get_sensor_info, test_get_sensor_info_grouped => test_get_sensor_info_body,
        fixtures("users", "roles", "user_roles")
    );

    async fn test_get_sensor_info_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                       state: AppState, test_sens: TestSensors) {
        create_test_api_keys(&state).await;

        test_invalid_auth(
            format!("/api/sensors/{}/info", &test_sens.johns_sensor.id).as_str(),
            Method::GET,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Access own sensor as Anne - should succeed ---

        let token = login(&ANNE, &state).await;

        let body = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.annes_sensor.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if permissions are returned correctly

        let sensor: SensorDetailResponse = serde_json::from_value(body).unwrap();

        for perm in sensor.sensor_info.permissions.iter() {
            assert_eq!(perm.role_id, TEST_SYS_ROLE);
            assert!(perm.allow_info && perm.allow_read && perm.allow_write);
        }

        // --- Access own sensor as John - should succeed ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.johns_sensor.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if correct data is returned

        let sensor: SensorDetailResponse = serde_json::from_value(body).unwrap();

        assert_eq!(sensor.sensor_info.name, test_sens.johns_sensor.name);
        assert_eq!(sensor.sensor_info.owner, Some(JOHN.id));
        assert!(sensor.user_permissions.has_all());
        assert_eq!(sensor.api_keys.len(), 2); // John has one read and one write api key
        assert_eq!(
            sensor.sensor_info.storage_type,
            SensorDataStorageType::Default
        );
        assert_eq!(sensor.sensor_info.storage_params, None);
        assert!(sensor.sensor_info.permissions.is_empty()); // No permissions set in this sensor

        for key in sensor.api_keys.iter() {
            // Validate both keys
            assert!(
                (key.operation == DBOperation::READ && key.name == "TestKeyRead"
                    || key.operation == DBOperation::WRITE && key.name == "TestKeyWrite")
                    && key.sensor_id == sensor.sensor_info.id
                    && key.user_id == JOHN.id
            );
        }

        // --- Access allowed sensor as John - should succeed ---

        let body = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.annes_sensor.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        let sensor: SensorDetailResponse = serde_json::from_value(body).unwrap();

        // John only as Info, Read, Write permissions
        assert!(
            sensor.user_permissions.has(UserSensorPerm::Info)
                && sensor.user_permissions.has(UserSensorPerm::Read)
                && sensor.user_permissions.has(UserSensorPerm::Write)
                && sensor.user_permissions.has(UserSensorPerm::ApiKeyRead)
                && sensor.user_permissions.has(UserSensorPerm::ApiKeyWrite)
                && !sensor.user_permissions.has(UserSensorPerm::Edit)
                && !sensor.user_permissions.has(UserSensorPerm::Delete)
        );

        // --- Access not-allowed sensor as John - should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.inaccessible.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Access not-allowed sensor as John (admin) - should succeed ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.inaccessible.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Access non-existing sensor as John (admin) - should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/info", Uuid::new_v4()),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Access public sensor as John (admin) - should succeed ---

        let _ = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.public.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Access public sensor without login - should succeed ---

        let body = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.public.id),
            Method::GET,
            None,
            None::<Value>,
            None,
            StatusCode::OK,
            &app,
        )
        .await;

        let sensor: SensorDetailResponse = serde_json::from_value(body).unwrap();

        // Guests can't view sensor permissions
        assert!(sensor.sensor_info.permissions.is_empty());
    }

    #[sqlx::test(migrations = "../migrations", fixtures("users", "roles", "user_roles"))]
    async fn test_create_sensor(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        fn create_request(name: String) -> CreateSensorRequest {
            CreateSensorRequest {
                name,
                description: Some("My new sensor!".to_string()),
                position: Some((50.0, 10.0)),
                permissions: vec![SensorPermissionRequest {
                    role_id: ROLE_SYSTEM_USER,
                    operations: vec![DBOperation::INFO, DBOperation::READ],
                }],
                columns: vec![
                    SensorColumn {
                        name: SanitizedString("col1".to_string()),
                        val_type: ColumnType::INT,
                        val_unit: "unit_1".to_string(),
                        val_ingest: ColumnIngest::LITERAL,
                    },
                    SensorColumn {
                        name: SanitizedString("col2".to_string()),
                        val_type: ColumnType::FLOAT,
                        val_unit: "unit_2".to_string(),
                        val_ingest: ColumnIngest::LITERAL,
                    },
                    SensorColumn {
                        name: SanitizedString("col3".to_string()),
                        val_type: ColumnType::STRING,
                        val_unit: "unit_3".to_string(),
                        val_ingest: ColumnIngest::LITERAL,
                    },
                ],
                storage: SensorDataStorageCfg {
                    variant: SensorDataStorageType::Default,
                    params: None,
                },
            }
        }

        test_invalid_auth(
            "/api/sensors/create",
            Method::POST,
            Some(create_request("NewSensorName".to_string())),
            &state,
            &app,
        )
        .await;

        // --- Create sensor as John - Should succeed ---

        let token = login(&JOHN, &state).await;

        let unique_sensor_name = "New Sensor Name";
        let sensor_info = create_request(unique_sensor_name.to_string());

        let sensor_name = sensor_info.name.clone();
        let sensor_descr = sensor_info.description.clone();
        let sensor_pos = sensor_info.position.clone();

        let body = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(sensor_info),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // Check if sensor data is correct

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();
        let sensor_id = Uuid::parse_str(&resp.uuid).unwrap();

        let sensor = cache::request_sensor(sensor_id, &state).await.unwrap();

        assert!(sensor.name.eq(&sensor_name));
        assert!(sensor.description.eq(&sensor_descr));
        assert!(
            sensor.position.eq(&sensor_pos),
            "{:?} != {sensor_pos:?}",
            sensor.position
        );
        assert_eq!(sensor.owner.unwrap(), JOHN.id);
        assert_eq!(sensor.storage_type, SensorDataStorageType::Default);

        for perm in sensor.permissions.iter() {
            assert_eq!(perm.role_id, ROLE_SYSTEM_USER);
            assert!(perm.allow_info && perm.allow_read);
        }

        // --- Create sensor again as John - Should fail ---

        let sensor_info = create_request(unique_sensor_name.to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(sensor_info),
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        )
        .await;

        // --- SQL injection via column name in CREATE TABLE DDL - Should work but not actually run the injection ---

        let mut inject_req = create_request("InjectionSensor".to_string());
        inject_req.columns[0].name =
            SanitizedString("col1 TEXT); DROP TABLE sensor; --".to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(inject_req),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- SQL injection with escape sequence - Should fail ---

        let mut inject_req = create_request("InjectionSensor".to_string());
        inject_req.columns[0].name =
            SanitizedString("col1\" TEXT); DROP TABLE sensor; --".to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(inject_req),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- Column name starting with a digit - Should work ---

        let mut inject_req = create_request("InjectionSensor2".to_string());
        inject_req.columns[0].name = SanitizedString("1col".to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(inject_req),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Empty column name - Should fail ---

        let mut inject_req = create_request("InjectionSensor3".to_string());
        inject_req.columns[0].name = SanitizedString("".to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(inject_req),
            Some(token.clone()),
            StatusCode::INTERNAL_SERVER_ERROR,
            &app,
        )
        .await;

        // --- Invalid (reserved) column names - Should fail ---

        let mut invalid_req = create_request("InvalidSensorCol".to_string());
        invalid_req.columns[0].name = SanitizedString(TIME_COL_NAME.to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(invalid_req),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        let mut invalid_req = create_request("InvalidSensorCol".to_string());
        invalid_req.columns[0].name = SanitizedString(TIME_COL_ALIAS.to_string());

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(invalid_req),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- Empty columns - Should fail ---

        let mut empty_req = create_request("InvalidSensorCol".to_string());
        empty_req.columns.clear();

        let _ = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(empty_req),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;
    }

    sensor_variant_tests!(
        test_edit_sensor, test_edit_sensor_grouped => test_edit_sensor_body,
        fixtures("users", "roles", "user_roles")
    );

    async fn test_edit_sensor_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                   state: AppState, test_sens: TestSensors) {
        let test_keys = create_test_api_keys(&state).await;

        fn edit_request(name: String) -> EditSensorRequest {
            // Sensor of john which now revokes permissions for Anne's role (system_test_role)
            EditSensorRequest {
                name,
                description: Some("My new sensor!".to_string()),
                position: Some((50.0, 10.0)),
                permissions: vec![
                    SensorPermissionRequest {
                        role_id: ROLE_SYSTEM_USER,
                        operations: vec![DBOperation::READ],
                    },
                    SensorPermissionRequest {
                        role_id: TEST_SYS_ROLE,
                        operations: vec![],
                    },
                ],
                columns: None,
                storage: SensorDataStorageCfg {
                    variant: SensorDataStorageType::RingBufferCount,
                    params: json!({"count": 10}).as_object().cloned(),
                },
            }
        }

        test_invalid_auth(
            format!("/api/sensors/{}/edit", test_sens.johns_sensor.id).as_str(),
            Method::POST,
            Some(edit_request("MyNewName".to_string())),
            &state,
            &app,
        )
        .await;

        // --- Edit allowed (own) sensor as anne - Should succeed ---

        let anne_token = login(&ANNE, &state).await;

        let sensor_info = edit_request("MyNewName".to_string());

        let sensor_name = sensor_info.name.clone();
        let sensor_descr = sensor_info.description.clone();
        let sensor_pos = sensor_info.position.clone();

        let _ = execute_request(
            &format!("/api/sensors/{}/edit", test_sens.annes_sensor.id),
            Method::POST,
            None,
            Some(sensor_info),
            Some(anne_token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Check if new sensor data is correct

        let sensor = cache::request_sensor(test_sens.annes_sensor.id, &state)
            .await
            .unwrap();

        assert!(
            sensor.name.eq(&sensor_name)
                && sensor.description.eq(&sensor_descr)
                && sensor.position.eq(&sensor_pos)
                && sensor.storage_type == SensorDataStorageType::RingBufferCount
                && sensor.storage_params == json!({"count": 10}).as_object().cloned()
        );

        // --- Check if john is now not able anymore to read sensor info (permission removed) - Should fail ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/sensors/{}/info", &test_sens.annes_sensor.id),
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // Check if his API keys where removed for this sensor (had 2, now should have none valid)
        let john_keys: Vec<ApiKey> = test_keys
            .iter()
            .filter(|k| k.user_id == JOHN.id && k.sensor_id == test_sens.annes_sensor.id)
            .cloned()
            .collect();

        assert_eq!(john_keys.len(), 2);

        for k in john_keys {
            assert!(cache::request_api_key(k.id, &state).await.is_none());
        }

        // --- Edit not-allowed sensor as john - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/edit", test_sens.inaccessible.id),
            Method::POST,
            None,
            Some(edit_request("MyNewName".to_string())),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Edit not-allowed sensor as john (admin) - Should succeed ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/sensors/{}/edit", test_sens.inaccessible.id),
            Method::POST,
            None,
            Some(edit_request("MyNewName2".to_string())),
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Edit non-existing sensor as john (admin) - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/edit", Uuid::new_v4()),
            Method::POST,
            None,
            Some(edit_request("MyNewName2".to_string())),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // -------------------------------------- Column edits -------------------------------------

        // Sends a column edit request for the sensor and checks the response status.
        // On success, the edited columns must be applied and are returned.
        async fn edit_columns(sensor_id: Uuid, columns: Vec<EditSensorColumn>, status: StatusCode, token: &str, state: &AppState,
                              app: &impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>) -> Vec<SensorColumn> {
            let expected: Vec<SensorColumn> = columns.iter().map(|c| c.column.clone()).collect();

            let request = EditSensorRequest {
                columns: Some(columns),
                // No ring buffer, the column tests need all ingested rows
                storage: SensorDataStorageCfg {
                    variant: SensorDataStorageType::Default,
                    params: None,
                },
                ..edit_request("ColumnsEdited".to_string())
            };

            let _ = execute_request(
                &format!("/api/sensors/{}/edit", sensor_id),
                Method::POST,
                None,
                Some(request),
                Some(token.to_string()),
                status,
                app,
            )
            .await;

            if status == StatusCode::NO_CONTENT {
                assert_columns(sensor_id, false,&expected, state).await;
            }

            expected
        }

        // Sends a column edit (without type changes) and checks that no data is lost
        async fn assert_edit_keeps_data(sensor_id: Uuid, columns: Vec<EditSensorColumn>, token: &str, state: &AppState,
                                        app: &impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>) -> Vec<SensorColumn> {
            let before = load_data(sensor_id, state).await;

            let expected = edit_columns(sensor_id, columns.clone(), StatusCode::NO_CONTENT, token, state, app).await;

            assert_rows_kept(&before, &load_data(sensor_id, state).await, &columns);

            expected
        }

        let sensor_id = test_sens.johns_sensor.id;
        let sensor = cache::request_sensor(sensor_id, &state).await.unwrap();

        // --- Edit columns of a grouped sensor as john (admin) - Should fail (only allowed via the group) ---

        if sensor.group_id.is_some() {
            let unchanged = sensor.columns.iter().map(keep_col).collect();

            edit_columns(sensor_id, unchanged, StatusCode::BAD_REQUEST, &token, &state, &app).await;

            return;
        }

        let [int, float, string, string2]: [SensorColumn; 4] = test_sens.johns_sensor.columns.clone().try_into().unwrap();
        let all_kept = || vec![keep_col(&int), keep_col(&float), keep_col(&string), keep_col(&string2)];

        test_sens.johns_sensor.add_incrementing_sensor_data_raw(5, 0, 0, false, &state).await;

        // --- Various invalid column edits as john - Should fail ---

        let empty = Vec::new();

        let mut unknown = all_kept();
        unknown[0].prev_name = Some(SanitizedString("unknownCol".to_string()));

        let mut duplicated = all_kept();
        duplicated.push(new_col(&int.name.0, ColumnType::INT, ColumnIngest::LITERAL));

        let mut referenced_twice = all_kept();
        let mut copy = keep_col(&int);
        copy.column.name = SanitizedString("colCopy".to_string());
        referenced_twice.push(copy);

        let mut reserved_new = all_kept();
        reserved_new.push(new_col(TIME_COL_NAME, ColumnType::INT, ColumnIngest::LITERAL));

        let mut reserved_rename = all_kept();
        reserved_rename[0].column.name = SanitizedString(TIME_COL_ALIAS.to_string());

        // Strict STRING -> INT conversion of non-numeric values, after a deletion and rename (must be rolled back)
        let mut not_convertible = all_kept();
        not_convertible.pop(); // Remove last col
        not_convertible[0].column.name = SanitizedString("colRolledBack".to_string());
        not_convertible[2].column.val_type = ColumnType::INT; // Will fail since it's lossy and not force flag set

        // Strict FLOAT -> INT conversion of values with decimals (would be rounded)
        let mut rounded_strict = all_kept();
        rounded_strict[1].column.val_type = ColumnType::INT;

        for columns in [empty, unknown, duplicated, referenced_twice, reserved_new, reserved_rename, not_convertible, rounded_strict] {
            edit_columns(sensor_id, columns, StatusCode::BAD_REQUEST, &token, &state, &app).await;
        }

        // Nothing of the edits have been applied

        assert_columns(sensor_id, false,&test_sens.johns_sensor.columns, &state).await;
        assert_eq!(cache::request_sensor(sensor_id, &state).await.unwrap().name, sensor.name);
        assert_eq!(load_data(sensor_id, &state).await.len(), 5);

        // --- Rename, convert, delete and add columns as john - Should succeed ---

        let mut renamed = keep_col(&int); // Renamed, INT -> FLOAT (lossless), new unit
        renamed.column.name = SanitizedString("colRenamed".to_string());
        renamed.column.val_type = ColumnType::FLOAT;
        renamed.column.val_unit = "unit_new".to_string();

        let mut rounded = keep_col(&float); // FLOAT -> INT, forced (values with decimals are rounded)
        rounded.column.val_type = ColumnType::INT;
        rounded.force_conversion = true;

        let mut forced = keep_col(&string); // STRING -> FLOAT, forced (no value is convertible -> NULL)
        forced.column.val_type = ColumnType::FLOAT;
        forced.force_conversion = true;

        let added = new_col("colNew", ColumnType::INT, ColumnIngest::INCREMENTAL);

        let columns = vec![renamed, rounded, forced, added]; // col string2 is removed
        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Check the converted existing data

        let data = load_data(sensor_id, &state).await;

        assert_eq!(data.len(), 5);

        for (i, row) in data.iter().enumerate() {
            assert_eq!(row["colRenamed"], json!(i as f64));
            assert_eq!(row[float.name.0.as_str()], json!(i)); // round(1.11 * i) == i for i < 5
            assert_eq!(row.get(string.name.0.as_str()), Some(&Value::Null));
            assert_eq!(row.get("colNew"), Some(&Value::Null));
        }

        // Ingest new data with the edited columns (colNew increments 5, 6)

        let mut edited_sensor = test_sens.johns_sensor.clone();
        edited_sensor.columns = expected.clone();

        edited_sensor.add_incrementing_sensor_data_raw(2, 5, 0, false, &state).await;

        let data = load_data(sensor_id, &state).await;

        assert_eq!(data.len(), 7);
        assert_eq!(data[5]["colNew"], json!(5));
        assert_eq!(data[6]["colNew"], json!(11));

        // --- Swap column names, rename incremental column, change unit and ingest mode as john - Should succeed ---

        let mut swap_a = keep_col(&expected[0]); // colRenamed (FLOAT) -> col WithSpace
        swap_a.column.name = float.name.clone();

        let mut swap_b = keep_col(&expected[1]); // col WithSpace (INT) -> colRenamed
        swap_b.column.name = SanitizedString("colRenamed".to_string());

        let mut to_incr = keep_col(&expected[2]); // Same name, new unit, LITERAL -> INCREMENTAL
        to_incr.column.val_unit = "unit_x".to_string();
        to_incr.column.val_ingest = ColumnIngest::INCREMENTAL;

        let mut renamed_incr = keep_col(&expected[3]); // colNew -> colIncr
        renamed_incr.column.name = SanitizedString("colIncr".to_string());

        let columns = vec![swap_a, swap_b, to_incr, renamed_incr];
        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Ingest new data, incremental ingest must still work after the rename (colIncr increments 7, 8)
        // and start working for the column switched to incremental (increments 7.77, 8.88)

        edited_sensor.columns = expected.clone();
        edited_sensor.add_incrementing_sensor_data_raw(2, 7, 0, false, &state).await;

        let data = load_data(sensor_id, &state).await;

        assert_eq!(data.len(), 9);

        let mut prev_incr = 0.0;

        for (i, row) in data.iter().enumerate() {
            let swapped_float = if i < 5 { i as f64 } else { 1.11 * i as f64 };

            assert_eq!(row[float.name.0.as_str()], json!(swapped_float));
            assert_eq!(row["colRenamed"], json!(i));

            // NULL from the forced conversion, ingested literally for rows 5, 6 and incrementally from row 7 on
            let expected_incr = match i {
                0..=4 => Value::Null,
                5 | 6 => {
                    prev_incr = 1.11 * i as f64;
                    json!(prev_incr)
                }
                _ => {
                    prev_incr += 1.11 * i as f64;
                    json!(prev_incr)
                }
            };

            assert_eq!(row[string.name.0.as_str()], expected_incr);

            // NULL before the column was added, then incremented by i from row 5 on (5, 11, 18, 26)
            let expected_renamed_incr = if i < 5 { Value::Null } else { json!((5..=i).sum::<usize>()) };

            assert_eq!(row["colIncr"], expected_renamed_incr);
        }

        // --- Add STRING columns with numeric and mixed values as john - Should succeed ---

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();
        columns.push(new_col("colNum", ColumnType::STRING, ColumnIngest::LITERAL));
        columns.push(new_col("colMixed", ColumnType::STRING, ColumnIngest::LITERAL));

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        edited_sensor.columns = expected.clone();

        let sensor_info = Arc::new(cache::request_sensor(sensor_id, &state).await.unwrap());

        // colNum: all numeric, but "-7.0" isn't in normalized form. colMixed: partly non-numeric.
        for (num, mixed) in [("42", "42"), ("1.5", "1.5"), ("-7.0", "abc")] {
            let mut payload = edited_sensor.generate_valid_sensor_data();
            payload["colNum"] = json!(num);
            payload["colMixed"] = json!(mixed);

            let entry = SensorDataIngestEntry::from_json(payload, None);

            data_db::add_sensor_data(sensor_info.clone(), &vec![entry], state.clone()).await.unwrap();
        }

        assert_eq!(load_data(sensor_id, &state).await.len(), 12);

        // --- Strict STRING -> FLOAT/INT conversion of values that would change as john - Should fail ---

        // colNum -> FLOAT: only fails since "-7.0" would be normalized. colMixed -> FLOAT/INT: partly non-numeric.
        for (index, target) in [(4, ColumnType::FLOAT), (5, ColumnType::FLOAT), (5, ColumnType::INT)] {
            let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();
            columns[index].column.val_type = target;

            edit_columns(sensor_id, columns, StatusCode::BAD_REQUEST, &token, &state, &app).await;
        }

        assert_columns(sensor_id, false,&expected, &state).await;

        // --- Forced conversion of normalized and mixed values as john - Should succeed ---

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();

        columns[4].column.val_type = ColumnType::FLOAT; // colNum: all values convertible, "-7.0" normalized
        columns[4].force_conversion = true;

        columns[5].column.val_type = ColumnType::INT; // colMixed: only "42" is convertible, others -> NULL
        columns[5].force_conversion = true;

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        let data = load_data(sensor_id, &state).await;

        let nums: Vec<Value> = data.iter().map(|row| row["colNum"].clone()).collect();
        let mixed: Vec<Value> = data.iter().map(|row| row["colMixed"].clone()).collect();

        assert_eq!(nums[..9], vec![Value::Null; 9]);
        assert_eq!(nums[9..], [json!(42.0), json!(1.5), json!(-7.0)]);

        assert_eq!(mixed[..9], vec![Value::Null; 9]);
        assert_eq!(mixed[9..], [json!(42), Value::Null, Value::Null]);

        // --- Switch incremental column to literal, change type of incremental column as john - Should succeed ---

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();

        columns[2].column.val_ingest = ColumnIngest::LITERAL; // INCREMENTAL -> LITERAL

        columns[3].column.val_type = ColumnType::FLOAT; // colIncr: INT -> FLOAT, stays INCREMENTAL

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Last colIncr value: 26 incremented by the 3 rows above (INT 1 each), now converted to FLOAT

        assert_eq!(load_data(sensor_id, &state).await[11]["colIncr"], json!(29.0));

        edited_sensor.columns = expected.clone();
        edited_sensor.add_incrementing_sensor_data_raw(2, 12, 0, false, &state).await;

        let data = load_data(sensor_id, &state).await;

        assert_eq!(data.len(), 14);

        let mut prev_incr = 29.0;

        for i in 12..14 {
            // No longer incremented, stored literally
            assert_eq!(data[i][string.name.0.as_str()], json!(1.11 * i as f64));

            // Still incremented, now with FLOAT values
            prev_incr += 1.11 * i as f64;
            assert_eq!(data[i]["colIncr"], json!(prev_incr));
        }

        // --- Edit without column changes as john - Should succeed ---

        let unchanged = expected.iter().map(keep_col).collect();

        edit_columns(sensor_id, unchanged, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Data must be unchanged. The trigger of colIncr must be kept as well,
        // otherwise its deletion below fails (the trigger function is dropped without IF EXISTS).

        assert_eq!(load_data(sensor_id, &state).await, data);

        // --- Delete incremental column as john - Should succeed ---

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();
        columns.remove(3); // colIncr

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Ingest must still work (panics otherwise), a leftover trigger would reference the deleted column

        edited_sensor.columns = expected.clone();
        edited_sensor.add_incrementing_sensor_data_raw(1, 14, 0, false, &state).await;

        assert_eq!(load_data(sensor_id, &state).await.len(), 15);

        // --- Convert FLOAT and INT columns to STRING (lossless) as john - Should succeed ---

        let data_before = load_data(sensor_id, &state).await;

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();

        columns[0].column.val_type = ColumnType::STRING; // col WithSpace: FLOAT -> STRING
        columns[1].column.val_type = ColumnType::STRING; // colRenamed: INT -> STRING

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        // Every value must be kept as its text representation (NULL stays NULL)

        let data = load_data(sensor_id, &state).await;

        assert_eq!(data.len(), data_before.len());

        for (row, row_before) in data.iter().zip(data_before.iter()) {
            let float_before = &row_before[float.name.0.as_str()];
            let float_as_str = float_before.as_f64().map(|v| json!(v.to_string())).unwrap_or(Value::Null);

            assert_eq!(row[float.name.0.as_str()], float_as_str);

            let int_before = &row_before["colRenamed"];
            let int_as_str = int_before.as_i64().map(|v| json!(v.to_string())).unwrap_or(Value::Null);

            assert_eq!(row["colRenamed"], int_as_str);
        }

        // --- Convert STRING column with unchanged values back to INT as john - Should succeed without forcing ---

        let mut columns: Vec<EditSensorColumn> = expected.iter().map(keep_col).collect();

        columns[1].column.val_type = ColumnType::INT; // colRenamed: only normalized integers ("5", not "05")

        let expected = edit_columns(sensor_id, columns, StatusCode::NO_CONTENT, &token, &state, &app).await;

        for (row, row_before) in load_data(sensor_id, &state).await.iter().zip(data_before.iter()) {
            assert_eq!(row["colRenamed"], row_before["colRenamed"]);
        }

        // ----------------------------- Column edits keeping the data -----------------------------
        // Perform various chained re-namings to check if columns keep their data (under new name)

        // --- Open chain: c0 -> c1, c1 -> c2, c2 -> colChain as john - Should succeed ---

        let [c0, c1, c2, c3, c4]: [SensorColumn; 5] = expected.try_into().unwrap();

        let columns = vec![
            rename_col(&c0, &c1.name.0),
            rename_col(&c1, &c2.name.0),
            rename_col(&c2, "colChain"),
            keep_col(&c3),
            keep_col(&c4),
        ];

        let expected = assert_edit_keeps_data(sensor_id, columns, &token, &state, &app).await;

        // --- Rotation (closed chain): c0 -> c1, c1 -> c2, c2 -> c0 as john - Should succeed ---

        let [c0, c1, c2, c3, c4]: [SensorColumn; 5] = expected.try_into().unwrap();

        let columns = vec![
            rename_col(&c0, &c1.name.0),
            rename_col(&c1, &c2.name.0),
            rename_col(&c2, &c0.name.0),
            keep_col(&c3),
            keep_col(&c4),
        ];

        let expected = assert_edit_keeps_data(sensor_id, columns, &token, &state, &app).await;

        // --- Delete c3 and add a new column with the same name as john - Should succeed (new column is empty) ---

        let [c0, c1, c2, c3, c4]: [SensorColumn; 5] = expected.try_into().unwrap();

        let columns = vec![
            keep_col(&c0),
            keep_col(&c1),
            keep_col(&c2),
            new_col(&c3.name.0, ColumnType::INT, ColumnIngest::LITERAL),
            keep_col(&c4),
        ];

        let expected = assert_edit_keeps_data(sensor_id, columns, &token, &state, &app).await;

        // --- Rename, delete, add and change unit in one edit as john - Should succeed ---

        let [c0, _c1, c2, c3, c4]: [SensorColumn; 5] = expected.try_into().unwrap();

        let mut unit_changed = keep_col(&c2);
        unit_changed.column.val_unit = "unit_y".to_string();

        let columns = vec![
            rename_col(&c0, "colRenamedAgain"),
            unit_changed,
            keep_col(&c3),
            keep_col(&c4),
            new_col("colAdded", ColumnType::STRING, ColumnIngest::LITERAL),
        ]; // _c1 is deleted

        assert_edit_keeps_data(sensor_id, columns, &token, &state, &app).await;
    }

    sensor_variant_tests!(
        test_delete_sensor, test_delete_sensor_grouped => test_delete_sensor_body,
        fixtures("users", "roles", "user_roles")
    );

    async fn test_delete_sensor_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                     state: AppState, test_sens: TestSensors) {
        test_invalid_auth(
            format!("/api/sensors/{}/delete", test_sens.johns_sensor.id).as_str(),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Delete allowed (his own) sensor as john - Should succeed ---

        let token = login(&JOHN, &state).await;

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", test_sens.johns_sensor.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Delete allowed (his own) sensor as john again - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", test_sens.johns_sensor.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Delete un-allowed sensor as john - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", test_sens.inaccessible.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Delete un-allowed sensor as john (as admin) - Should succeed ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", test_sens.inaccessible.id),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // --- Delete non-existing sensor as john (as admin) - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", Uuid::new_v4()),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;
    }

    sensor_variant_tests!(
        test_create_sensor_api_key, test_create_sensor_api_key_grouped => test_create_sensor_api_key_body,
        fixtures("users", "roles", "user_roles")
    );

    async fn test_create_sensor_api_key_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                             state: AppState, test_sens: TestSensors) {
        let payload = CreateApiKeyRequest {
            name: "MyTestKey".to_string(),
            operation: DBOperation::READ,
        };

        test_invalid_auth(
            format!("/api/sensors/{}/api_key/create", test_sens.johns_sensor.id).as_str(),
            Method::POST,
            Some(payload.clone()),
            &state,
            &app,
        )
        .await;

        // --- Create allowed sensor key as john - Should succeed ---

        let token = login(&JOHN, &state).await;

        let body = execute_request(
            &format!("/api/sensors/{}/api_key/create", test_sens.johns_sensor.id),
            Method::POST,
            None,
            Some(payload.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        let key: ApiKey = serde_json::from_value(body).unwrap();

        // Validate correctness of key
        assert!(
            key.sensor_id == test_sens.johns_sensor.id
                && key.user_id == JOHN.id
                && key.operation == payload.operation
                && key.name == payload.name
        );

        // --- Create not allowed sensor key as john - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/api_key/create", test_sens.inaccessible.id),
            Method::POST,
            None,
            Some(payload.clone()),
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Create not allowed operation for allowed sensor as john - Should fail ---

        let payload_inv = CreateApiKeyRequest {
            name: "MyTestKey2".to_string(),
            operation: DBOperation::INFO,
        };

        let _ = execute_request(
            &format!("/api/sensors/{}/api_key/create", test_sens.johns_sensor.id),
            Method::POST,
            None,
            Some(payload_inv.clone()),
            Some(token.clone()),
            StatusCode::BAD_REQUEST,
            &app,
        )
        .await;

        // --- Create un-allowed sensor as john (as admin) - Should succeed ---

        role_db::assign_role(JOHN.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make John admin!");

        let _ = execute_request(
            &format!("/api/sensors/{}/api_key/create", test_sens.inaccessible.id),
            Method::POST,
            None,
            Some(payload.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        // --- Create key for non-existent sensor - Should fail ---

        let _ = execute_request(
            &format!("/api/sensors/{}/api_key/create", Uuid::new_v4()),
            Method::POST,
            None,
            Some(payload.clone()),
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;
    }

    sensor_variant_tests!(
        test_delete_sensor_api_key, test_delete_sensor_api_key_grouped => test_delete_sensor_api_key_body,
        fixtures("users", "roles", "user_roles")
    );

    async fn test_delete_sensor_api_key_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                             state: AppState, test_sens: TestSensors) {
        let test_keys = create_test_api_keys(&state).await;

        let john_key_read_allowed = test_keys
            .iter()
            .find(|k| {
                k.user_id == JOHN.id
                    && k.sensor_id == test_sens.johns_sensor.id
                    && k.operation == DBOperation::READ
            })
            .unwrap()
            .id;
        let john_key_write_allowed = test_keys
            .iter()
            .find(|k| {
                k.user_id == JOHN.id
                    && k.sensor_id == test_sens.johns_sensor.id
                    && k.operation == DBOperation::WRITE
            })
            .unwrap()
            .id;

        test_invalid_auth(
            format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.annes_sensor.id, john_key_read_allowed
            )
            .as_str(),
            Method::DELETE,
            None::<Value>,
            &state,
            &app,
        )
        .await;

        // --- Delete key of another sensor via own sensor as john - Should fail ---

        let token = login(&JOHN, &state).await;

        let john_key_annes_sensor = test_keys
            .iter()
            .find(|k| {
                k.user_id == JOHN.id
                    && k.sensor_id == test_sens.annes_sensor.id
                    && k.operation == DBOperation::WRITE
            })
            .unwrap()
            .id;

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id, john_key_annes_sensor
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // Check that the key still exists
        assert!(cache::request_api_key(john_key_annes_sensor, &state)
            .await
            .is_some());

        // --- Delete allowed sensor key as john - Should succeed ---

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id, john_key_read_allowed
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;

        // Check if key really deleted
        assert!(cache::request_api_key(john_key_read_allowed, &state)
            .await
            .is_none());

        // --- Delete allowed sensor key as john again - Should fail ---

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id, john_key_read_allowed
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Delete not existing key as john - Should fail ---

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id,
                Uuid::new_v4()
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NOT_FOUND,
            &app,
        )
        .await;

        // --- Delete not allowed key as anne - Should fail ----

        let token = login(&ANNE, &state).await;

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id, john_key_write_allowed
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::FORBIDDEN,
            &app,
        )
        .await;

        // --- Delete not allowed key as anne (admin) - Should succeed ----

        role_db::assign_role(ANNE.id, ROLE_SYSTEM_ADMIN, true, &state)
            .await
            .expect("Failed to make Anne admin!");

        let _ = execute_request(
            &format!(
                "/api/sensors/{}/api_key/{}/delete",
                test_sens.johns_sensor.id, john_key_write_allowed
            ),
            Method::DELETE,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::NO_CONTENT,
            &app,
        )
        .await;
    }
}
