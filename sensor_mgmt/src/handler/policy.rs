use crate::database::models::db_structs::DBOperation;
use crate::database::models::sensor::FullSensorInfo;
use crate::database::sensor_db;
use crate::database::user_db::is_admin_user;
use crate::features::cache;
use crate::features::user_sens_perm::UserSensorPerm;
use crate::state::AppState;
use crate::utils::AppError;

/// Checks, if the user is logged in and verified. Returns the user id or an Unauthorized error.
pub async fn require_login(user_id: Option<uuid::Uuid>, state: &AppState) -> Result<uuid::Uuid, AppError> {
    let Some(user_id) = user_id else {
        return Err(AppError::unauthorized("You are not logged in, please provide token"));
    };

    let user = cache::request_user(user_id, state).await;

    match user {
        None => Err(AppError::unauthorized("User does not exists!")),
        Some(user) if !user.verified => Err(AppError::unauthorized("User has not been verified!")),
        Some(_) => Ok(user_id),
    }
}

/// Checks, if the user is a logged in admin user. Returns the user id, an Unauthorized error without valid login
/// or a Forbidden error for non-admins.
pub async fn require_admin(user_id: Option<uuid::Uuid>, state: &AppState) -> Result<uuid::Uuid, AppError> {
    let user_id = require_login(user_id, &state).await?;

    match is_admin_user(user_id, &state).await {
        false => Err(AppError::forbidden("No admin permissions!")),
        true => Ok(user_id),
    }
}

/// Checks, if the user (if valid and verified login) or guest has the specified permissions for the sensor.
/// Returns NotFound if the sensor does not exist, Forbidden if a logged-in user or Unauthorized if a guest misses
/// the permission.
pub async fn require_sensor_permission(
    user_id: Option<uuid::Uuid>,
    sensor_id: uuid::Uuid,
    perm: UserSensorPerm,
    state: &AppState,
) -> Result<(), AppError> {
    // Extracts user id if login is valid or None (Guest)

    let login_id = require_login(user_id, &state).await.ok();

    let sensor = match cache::request_sensor(sensor_id, &state).await {
        Some(sensor) => sensor,
        None => return Err(AppError::not_found(format!("Sensor with id {} not found!", sensor_id))),
    };

    let permissions = sensor_db::get_user_sensor_permissions(login_id, &sensor, &state).await;

    match permissions.has(perm) {
        true => Ok(()),
        false => Err(AppError::no_permission(login_id.is_some(), "No permissions to perform operation on sensor!")),
    }
}

/// Checks access to the sensor data via api key or, if no valid key is provided, via guest permissions.
/// Returns Forbidden if an existing key doesn't match the sensor or operation, Unauthorized if guest access is
/// missing.
pub async fn require_sensor_key_permission(
    sensor_id: uuid::Uuid,
    key: Option<uuid::Uuid>,
    op: DBOperation,
    state: &AppState,
) -> Result<FullSensorInfo, AppError> {
    let sensor = match cache::request_sensor(sensor_id, &state).await {
        Some(sensor) => sensor,
        None => return Err(AppError::not_found(format!("Sensor with id {} not found!", sensor_id))),
    };

    let perm = match op {
        DBOperation::READ => UserSensorPerm::Read,
        DBOperation::WRITE => UserSensorPerm::Write,
        // Only called with READ or WRITE
        _ => return Err(AppError::internal("Invalid operation for api key access!")),
    };

    // Invalid keys fall back to guest access

    let api_key = match key {
        Some(key) => cache::request_api_key(key, &state).await,
        None => None,
    };

    let has_access = match &api_key {
        Some(key) => key.sensor_id == sensor_id && key.operation == op,
        None => sensor_db::get_user_sensor_permissions(None, &sensor, &state).await.has(perm),
    };

    match has_access {
        true => Ok(sensor),
        false => Err(AppError::no_permission(api_key.is_some(), "No permissions to access sensor data!")),
    }
}
