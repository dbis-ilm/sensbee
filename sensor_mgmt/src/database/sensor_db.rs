use crate::database::models::api_key::ApiKey;
use crate::database::models::db_structs::DBOperation;
use crate::database::models::db_structs::SanitizedString;
use crate::database::models::role::ROLE_SYSTEM_GUEST;
use crate::database::models::sensor::{ColumnIngest, ColumnType, FullSensorInfo, SensorColumn, ShortSensorInfo, GROUPED_TIME_COL_NAME, TIME_COL_ALIAS, TIME_COL_NAME};
use crate::database::models::user::UserInfo;
use crate::features::cache;
use crate::features::sensor_col_ingest::{
    register_sensor_col_ingest, unregister_sensor_col_ingest,
};
use crate::features::sensor_data_storage::{register_sensor_data_storage, remove_sensor_data_storage, unregister_sensor_data_storage};
use crate::features::user_sens_perm::{UserSensorPerm, UserSensorPermissions};
use crate::handler::models::requests::{CreateApiKeyRequest, CreateSensorRequest, EditSensorColumn, EditSensorRequest, SensorDataDeletionParams, SensorPermissionRequest};
use crate::handler::models::responses::GenericUuidResponse;
use crate::{database::models::sensor_perm::SensorPermission, state::AppState};
use crate::utils::AppError;
use serde_json::Value;
use std::collections::HashSet;
use sqlx::{query_builder::QueryBuilder, PgConnection, Postgres, Row, Transaction};
use tracing::error;
use crate::database::data_db::delete_sensor_data;
use crate::database::models::sensor_group::{ShortGroupInfo, GROUP_SENSOR_COL_NAME};

/* --------------------------------------------- List ---------------------------------------------- */

/// Return a list of all registered sensors.
pub async fn get_sensor_overview(state: &AppState) -> anyhow::Result<Vec<ShortSensorInfo>> {
    //TODO: Should we cache this as well?
    let rows = sqlx::query(
        r#"SELECT s.id, s.name, s.longitude, s.latitude, s.owner, s.group_id, g.name AS group_name
        FROM sensor s
        LEFT JOIN sensor_group g ON g.id = s.group_id"#,
    )
    .fetch_all(&state.db)
    .await
    .unwrap_or_default();

    let sensors = rows
        .iter()
        .map(|row| -> anyhow::Result<ShortSensorInfo> {
            let group_id: Option<uuid::Uuid> = row.try_get("group_id")?;
            let group_name: Option<String> = row.try_get("group_name")?;

            Ok(ShortSensorInfo {
                id: row.try_get("id")?,
                name: row.try_get("name")?,
                latitude: row.try_get("latitude")?,
                longitude: row.try_get("longitude")?,
                owner_id: row.try_get("owner")?,
                // Both are set or both are NULL (LEFT JOIN on the group's primary key)
                group: group_id.zip(group_name).map(|(id, name)| ShortGroupInfo { id, name }),
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;

    Ok(sensors)
}

/* --------------------------------------------- Info ---------------------------------------------- */

/// Retrieve the complete information about a sensor from the database and return it
/// in the form of a FullSensorInfo object. Should only be called from the cache and not directly.
pub async fn get_full_sensor_info(
    sensor_id: uuid::Uuid,
    conn: &mut PgConnection,
) -> anyhow::Result<FullSensorInfo> {
    // Retrieve the general information from the sensor table

    let sensor_info = match sqlx::query(r#"
        SELECT id, name, longitude, latitude, description, owner, storage_type, storage_params, group_id
        FROM sensor s
        WHERE s.id = $1"#)
        .bind(sensor_id)
        .fetch_one(&mut *conn)
        .await {
        Ok(info) => info,
        Err(err) => {
            error!("Information for sensor {} not found!", sensor_id);
            anyhow::bail!(err)
        }
    };

    let name = sensor_info.get("name");
    let longitude: Option<f64> = sensor_info.get("longitude");
    let latitude: Option<f64> = sensor_info.get("latitude");
    let description = sensor_info.get("description");
    let owner: Option<uuid::Uuid> = sensor_info.get("owner");
    let group_id: Option<uuid::Uuid> = sensor_info.get("group_id");
    let raw_storage_type: String = sensor_info.get("storage_type");
    let raw_storage_params: String = sensor_info.get("storage_params");

    let storage_type = serde_json::from_str(&raw_storage_type)?;
    let storage_params = match serde_json::from_str::<Value>(&raw_storage_params) {
        Ok(Value::Object(map)) => Some(map), // If it's a JSON object, return the map
        _ => None,
    };

    let sensor_position: Option<(f64, f64)> = if longitude.is_some() && latitude.is_some() {
        Some((latitude.unwrap(), longitude.unwrap()))
    } else {
        None
    };

    // Retrieve schema information for the sensor. If sensor is part of a group, it does not possess
    // an own schema table entry but rather relies on values from group schema table!

    let columns = match get_sensor_data_columns(group_id.unwrap_or(sensor_id), group_id.is_some(), conn).await {
        Ok(cols) => cols,
        Err(err) => {
            error!("Schema information for sensor {} not found!", sensor_id);
            anyhow::bail!(err)
        }
    };

    // Get sensor permissions

    let perm_res = sqlx::query_as::<_, SensorPermission>(
        "SELECT * FROM sensor_permissions WHERE sensor_id=$1",
    )
    .bind(sensor_id)
    .fetch_all(&mut *conn)
    .await;

    if let Err(err) = perm_res {
        error!("Couldn't fetch permissions for sensor {}!", sensor_id);
        anyhow::bail!(err)
    }

    Ok(FullSensorInfo {
        id: sensor_id,
        name,
        description,
        position: sensor_position,
        owner,
        group_id,
        columns,
        permissions: perm_res?,
        storage_type,
        storage_params
    })
}

pub async fn get_sensor_data_columns(id: uuid::Uuid, group_mode: bool, conn: &mut PgConnection) -> anyhow::Result<Vec<SensorColumn>> {
    // Retrieve the schema information

    let schema_table = if group_mode {"sensor_group_schema"} else {"sensor_schema"};

    let col_rows = sqlx::query(&format!(
        "SELECT col_name, col_type, col_unit, col_ingest FROM {} WHERE {} = $1",
        schema_table,
        if group_mode { "group_id" } else { "sensor_id" }
    ))
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(|err| anyhow::anyhow!("Couldn't retrieve columns: {err}"))?;

    // Parse into SensorColumn data structure

    let mut columns: Vec<SensorColumn> = Vec::with_capacity(col_rows.len());
    for row in col_rows {
        let c_type: i32 = row.get("col_type");
        let c_ingest: i32 = row.get("col_ingest");

        columns.push(SensorColumn {
            name: SanitizedString(row.get("col_name")),
            val_type: ColumnType::from_integer(c_type),
            val_unit: row.get("col_unit"),
            val_ingest: ColumnIngest::from_integer(c_ingest),
        });
    }

    Ok(columns)
}

/* -------------------------------------------- Delete --------------------------------------------- */

/// Delete all information about the sensor and its data table from the database. The sensor
/// is identified by a UUID.
pub async fn delete_sensor(sensor_id: uuid::Uuid, state: &AppState) -> anyhow::Result<()> {
    let sensor = cache::request_sensor(sensor_id, &state)
        .await
        .ok_or_else(|| AppError::not_found(format!("No sensor with id {}!", sensor_id)))?;

    let mut tx = state.db.begin().await?;

    // First, delete the data table and schema information. ONLY do this if sensor is not part of a
    // group, since grouped sensors do not have an own data table and schema table entry!

    let delete_res = if sensor.group_id.is_none() { // No group -> delete full table & schema information
        delete_sensor_data_table(sensor.id, sensor.get_table_name(), false, &sensor.columns, tx.as_mut()).await
    } else { // Grouped -> only remove data entries from the shared table (since sensor does not possess own data table anymore)
        unregister_sensor_data_storage(&sensor, tx.as_mut(), &state).await?;

        let mut params = SensorDataDeletionParams::default();
        params.purge = Some(true);

        delete_sensor_data(sensor.id, params, state).await
    };

    if let Err(err) = delete_res {
        let _ = tx.rollback().await;
        error!("Deletion of sensor data/table failed");
        anyhow::bail!(err);
    }

    // Next, delete the sensor permissions

    let query_result = sqlx::query(r#"DELETE FROM sensor_permissions WHERE sensor_id = $1"#)
        .bind(sensor_id.clone())
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        anyhow::bail!(err)
    }

    // Next, delete the existing api_keys

    let query_result = sqlx::query("DELETE FROM api_keys WHERE sensor_id = $1")
        .bind(sensor_id.clone())
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        anyhow::bail!(err)
    }

    // And finally, the entry in the sensor table

    let query_result = sqlx::query(r#"DELETE FROM sensor WHERE id = $1"#)
        .bind(sensor_id.clone())
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        anyhow::bail!(err)
    }

    tx.commit().await?;

    cache::purge_sensor(sensor_id, state);
    cache::purge_api_keys_for_sensor(sensor_id, state);
    if sensor.group_id.is_some() {
        cache::purge_group(sensor.group_id.unwrap(), state);
    }

    Ok(())
}

/// Deletes the data table for the specified sensor/sensor_group and removes the specified columns/ingest_mode/storage_mode from the schema table.
pub async fn delete_sensor_data_table(id: uuid::Uuid, table_name: String, group_mode: bool, cols: &Vec<SensorColumn>, tx: &mut PgConnection) -> anyhow::Result<()> {
    // Delete the actual data table

    let mut drop_stmt = String::new();
    drop_stmt.push_str(format!("DROP TABLE \"{}\"", table_name).as_str());

    let query_result = sqlx::query(&drop_stmt)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        anyhow::bail!(err)
    }

    // Delete the schema information from the schema table

    let table = if group_mode { "sensor_group_schema" } else { "sensor_schema" };
    let column = if group_mode { "group_id" } else { "sensor_id" };

    let query_result = sqlx::query(&format!(r#"DELETE FROM {table} WHERE {column} = $1"#))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());
    if let Err(err) = query_result {
        anyhow::bail!(err)
    }

    // Remove the data column ingest modes

    for col in cols {
        unregister_sensor_col_ingest(&table_name, col, tx.as_mut()).await?;
    }

    // Remove the data table storage mode

    remove_sensor_data_storage(&table_name, tx.as_mut()).await?;

    Ok(())
}

/* --------------------------------------------- Edit ---------------------------------------------- */

/// Edits information about an existing sensor.
/// Only attributes specified by the EditSensorRequest object may be modified.
pub async fn edit_sensor(
    sensor_id: uuid::Uuid,
    body: EditSensorRequest,
    state: &AppState,
) -> anyhow::Result<()> {
    let mut sensor = cache::request_sensor(sensor_id, &state)
        .await
        .ok_or_else(|| AppError::not_found(format!("No sensor with id {}!", sensor_id)))?;

    let (lat, long) = match body.position {
        Some((lat, long)) => (Some(lat), Some(long)),
        None => (None, None),
    };

    let mut tx = state.db.begin().await?;

    let query_result =
        sqlx::query(r#"UPDATE sensor SET name=$1, description=$2, longitude=$3, latitude=$4, storage_type=$5, storage_params=$6 WHERE id=$7"#)
            .bind(body.name)
            .bind(body.description)
            .bind(long)
            .bind(lat)
            .bind(serde_json::to_string(&body.storage.variant)?)
            .bind(serde_json::to_string(&body.storage.params)?)
            .bind(sensor_id.clone())
            .execute(&mut *tx)
            .await
            .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        error!("UPDATE of sensor failed!");
        anyhow::bail!(err)
    }

    // Edit columns (if changed and no group sensor)

    if let Some(columns) = &body.columns {
        if sensor.group_id.is_some() {
            let _ = tx.rollback().await;

            return Err(AppError::bad_request(format!("Edit of columns not allowed for grouped sensor {}!", sensor.id)).into());
        }

        let edit_res = edit_sensor_data_table(sensor.id, sensor.get_table_name(), false, &sensor.columns, columns, tx.as_mut()).await;

        if let Err(err) = edit_res {
            let _ = tx.rollback().await;
            error!("Edit of columns for sensor {} failed!", sensor_id);
            return Err(err);
        }
    }

    // Register new data storage strategy (if changed)

    if sensor.storage_type != body.storage.variant || sensor.storage_params != body.storage.params {
        sensor.storage_type = body.storage.variant;
        sensor.storage_params = body.storage.params;

        let res = register_sensor_data_storage(&sensor, tx.as_mut(), &state).await;

        if let Err(err) = res {
            let _ = tx.rollback().await;
            error!(
                "Couldn't setup new data storage for sensor with id {}!",
                sensor_id
            );
            anyhow::bail!(err);
        }
    }

    // Edit permissions

    let perm_query = update_sensor_access(sensor_id, false, body.permissions, &state, &mut tx).await;

    if let Err(err) = perm_query {
        let _ = tx.rollback().await;
        error!("Couldn't set permissions for sensor with id {}!", sensor_id);
        anyhow::bail!(err);
    }

    tx.commit().await?;

    cache::purge_sensor(sensor_id, state);

    Ok(())
}


/// Edits the data columns of the specified sensor/sensor_group and updates the schema table + column ingest modes accordingly.
/// New columns are matched with the existing ones via their prev_name: Unreferenced existing columns are deleted,
/// entries without prev_name are added and referenced columns are renamed/converted/updated, if required.
pub async fn edit_sensor_data_table(id: uuid::Uuid, table_name: String, group_mode: bool, old_cols: &Vec<SensorColumn>, new_cols: &Vec<EditSensorColumn>, tx: &mut PgConnection) -> anyhow::Result<()> {
    if new_cols.is_empty() {
        return Err(AppError::bad_request("Columns can't be empty!").into());
    }

    // Validate the new columns and resolve the existing column each of them replaces

    let mut new_names: HashSet<&str> = HashSet::new();
    let mut kept_names: HashSet<&str> = HashSet::new();
    let mut changes: Vec<(Option<&SensorColumn>, &EditSensorColumn)> = Vec::with_capacity(new_cols.len());

    for col in new_cols {
        let name = col.column.name.0.as_str();

        if matches!(name, TIME_COL_NAME | TIME_COL_ALIAS | GROUPED_TIME_COL_NAME | GROUP_SENSOR_COL_NAME) {
            return Err(AppError::bad_request(format!("Invalid column name! {}", name)).into());
        }

        if !new_names.insert(name) {
            return Err(AppError::bad_request(format!("Duplicated column name {}!", name)).into());
        }

        let prev = match &col.prev_name {
            Some(prev_name) => {
                let prev = old_cols.iter().find(|c| c.name == *prev_name)
                    .ok_or_else(|| AppError::bad_request(format!("Unknown column {}!", prev_name)))?;

                if !kept_names.insert(prev_name.0.as_str()) {
                    return Err(AppError::bad_request(format!("Column {} is referenced multiple times!", prev_name)).into());
                }

                Some(prev)
            }
            None => None,
        };

        changes.push((prev, col));
    }

    // Delete columns which are no longer referenced

    for old in old_cols.iter().filter(|c| !kept_names.contains(c.name.0.as_str())) {
        unregister_sensor_col_ingest(&table_name, old, tx.as_mut()).await?;

        execute_col_edit_stmt(&format!(r#"ALTER TABLE "{}" DROP COLUMN "{}""#, table_name, old.name), tx).await?;
    }

    // Remove ingest modes of kept columns which are invalidated by the edit (no-op for literal ingest).
    // Incremental triggers are bound to the column name, so this must happen before renaming.

    for (prev, col) in changes.iter() {
        if let Some(prev) = prev {
            if col_ingest_invalidated(prev, &col.column) {
                unregister_sensor_col_ingest(&table_name, prev, tx.as_mut()).await?;
            }
        }
    }

    // Rename columns in two steps via temporary names, so that swapped names don't collide

    let mut renamed: Vec<(&SensorColumn, &EditSensorColumn)> = Vec::new();
    for (prev, col) in changes.iter() {
        if let Some(prev) = prev {
            if prev.name != col.column.name {
                renamed.push((*prev, *col));
            }
        }
    }

    for (index, (prev, _)) in renamed.iter().enumerate() {
        execute_col_edit_stmt(&format!(r#"ALTER TABLE "{}" RENAME COLUMN "{}" TO "_col_edit_tmp_{}""#, table_name, prev.name, index), tx).await?;
    }

    for (index, (_, col)) in renamed.iter().enumerate() {
        execute_col_edit_stmt(&format!(r#"ALTER TABLE "{}" RENAME COLUMN "_col_edit_tmp_{}" TO "{}""#, table_name, index, col.column.name), tx).await?;
    }

    // Convert column types (columns already carry their new names)

    for (prev, col) in changes.iter() {
        if let Some(prev) = prev {
            if prev.val_type != col.column.val_type {
                convert_data_col_type(&table_name, col, prev.val_type, tx).await?;
            }
        }
    }

    // Add new columns

    for (_, col) in changes.iter().filter(|(prev, _)| prev.is_none()) {
        execute_col_edit_stmt(&format!(r#"ALTER TABLE "{}" ADD COLUMN "{}" {}"#, table_name, col.column.name, col.column.val_type.to_sql_type()), tx).await?;
    }

    // (Re-)register ingest modes of new and invalidated columns

    for (prev, col) in changes.iter() {
        let register = match prev {
            Some(prev) => col_ingest_invalidated(prev, &col.column),
            None => true,
        };

        if register {
            let col_ingest_res =
                register_sensor_col_ingest(&table_name, col.column.name.clone(), group_mode, col.column.val_ingest, tx.as_mut())
                    .await;

            if let Err(err) = col_ingest_res {
                error!(
                    "Couldn't setup data ingest mode '{:?}' for col '{}' of sensor '{}'!",
                    col.column.val_ingest, col.column.name, id
                );
                anyhow::bail!(err);
            }
        }
    }

    // Rewrite the schema information in schema table (first delete old entry and then add new)

    let schema_table = if group_mode { "sensor_group_schema" } else { "sensor_schema" };
    let id_col = if group_mode { "group_id" } else { "sensor_id" };

    let query_result = sqlx::query(&format!(r#"DELETE FROM {schema_table} WHERE {id_col} = $1"#))
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        error!("DELETE FROM schema table failed");
        anyhow::bail!(err)
    }

    for col in new_cols {
        let query_result = sqlx::query(&format!(
            r#"INSERT INTO {schema_table} ({id_col}, col_name, col_type, col_unit, col_ingest)
            VALUES ($1, $2, $3, $4, $5)
            "#)
        )
            .bind(id)
            .bind(col.column.name.to_string())
            .bind(col.column.val_type.to_sql_value())
            .bind(col.column.val_unit.to_string())
            .bind(col.column.val_ingest.to_sql_value())
            .execute(&mut *tx)
            .await
            .map_err(|err: sqlx::Error| err.to_string());

        if let Err(err) = query_result {
            error!("INSERT INTO schema table failed");
            anyhow::bail!(err)
        }
    }

    Ok(())
}

/// Whether the ingest mode of a column must be re-registered, since the ingest triggers depend on name and type.
fn col_ingest_invalidated(prev: &SensorColumn, new: &SensorColumn) -> bool {
    prev.name != new.name || prev.val_type != new.val_type || prev.val_ingest != new.val_ingest
}

/// Converts the data type of data column. Lossy conversions are rejected if any value would change (FLOAT values with
/// decimals are rounded, STRING values are normalized, e.g. "007" -> 7) or can't be converted at all. If forced,
/// convertible values are converted and the others are replaced with NULL.
async fn convert_data_col_type(table_name: &str, col: &EditSensorColumn, prev_type: ColumnType, tx: &mut PgConnection) -> anyhow::Result<()> {
    let name = &col.column.name;
    let target = col.column.val_type.to_sql_type();

    let using = match (prev_type, col.column.val_type) {
        // Lossless: Any value can be represented as string, INT values as FLOAT
        (_, ColumnType::STRING) | (ColumnType::INT, ColumnType::FLOAT) => format!(r#""{}"::{}"#, name, target),
        // Lossy: FLOAT values are rounded, STRING values must be parsable
        (prev, _) => {
            let src = if prev == ColumnType::FLOAT { format!(r#"ROUND("{}")::text"#, name) } else { format!(r#""{}""#, name) };
            let valid = format!("pg_input_is_valid({}, '{}')", src, target);

            if !col.force_conversion {
                // Reject if any value would change or can't be converted. Converted values must be equal to the stored
                // ones: FLOAT values without decimals, STRING values in the normalized form of the target type.
                // CASE: only valid values may be cast (AND doesn't guarantee to evaluate the validity first).

                let unchanged = if prev == ColumnType::FLOAT {
                    format!(r#"ROUND("{0}") = "{0}""#, name)
                } else {
                    format!(r#""{0}"::{1}::text = "{0}""#, name, target)
                };

                let count_stmt = format!(
                    r#"SELECT COUNT(*) FROM "{}" WHERE "{}" IS NOT NULL AND NOT (CASE WHEN {} THEN {} ELSE false END)"#,
                    table_name, name, valid, unchanged
                );
                let changed: i64 = sqlx::query_scalar(&count_stmt).fetch_one(&mut *tx).await?;

                if changed > 0 {
                    return Err(AppError::bad_request(format!(
                        "Column {}: {} values would change or can't be converted to {}! Use forced conversion to convert \
                        them anyway (values that can't be converted become NULL).",
                        name, changed, target
                    )).into());
                }
            }

            // DB-driven lossy conversion
            format!("CASE WHEN {} THEN ({})::{} END", valid, src, target)
        }
    };

    execute_col_edit_stmt(&format!(r#"ALTER TABLE "{}" ALTER COLUMN "{}" TYPE {} USING {}"#, table_name, name, target, using), tx).await
}

/// Executes a single statement of a data column edit.
async fn execute_col_edit_stmt(stmt: &str, tx: &mut PgConnection) -> anyhow::Result<()> {
    let query_result = sqlx::query(stmt)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        error!("Column edit failed: {}", stmt);
        anyhow::bail!(err)
    }

    Ok(())
}

/* -------------------------------------------- Create --------------------------------------------- */

/// Register a new non-grouped sensor by creating the schema information and creating the data table.
/// All the required information are passed via a CreateSensorRequest object.
/// If a user is given, it becomes the owner of the sensor.
pub async fn create_sensor(
    body: CreateSensorRequest,
    user_id: Option<uuid::Uuid>,
    state: &AppState,
) -> anyhow::Result<GenericUuidResponse> {
    // create a new Sensor
    let sensor = FullSensorInfo {
        id: uuid::Uuid::new_v4(),
        name: body.name,
        description: body.description,
        position: body.position,
        owner: user_id.map(|u| u),
        group_id: None,
        columns: body.columns,
        permissions: vec![],
        storage_type: body.storage.variant,
        storage_params: body.storage.params,
    };

    let mut tx = state.db.begin().await?;

    let (lat, long) = match body.position {
        Some((lat, long)) => (Some(lat), Some(long)),
        None => (None, None),
    };

    let query_result = sqlx::query(
r#"INSERT INTO sensor (id, name, description, longitude, latitude, owner, storage_type, storage_params)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
    )
    .bind(sensor.id)
    .bind(sensor.name.clone())
    .bind(sensor.description.clone())
    .bind(long)
    .bind(lat)
    .bind(sensor.owner)
    .bind(serde_json::to_string(&sensor.storage_type)?)
    .bind(serde_json::to_string(&sensor.storage_params)?)
    .execute(&mut *tx)
    .await
    .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        error!("INSERT INTO sensor failed");
        anyhow::bail!(err)
    }

    // Create actual sensor table and its columns entries in the sensor_schema + ingest modes

    let creat_res = create_sensor_data_table(sensor.id, sensor.get_table_name(), false, &sensor.columns, tx.as_mut()).await;
    if let Err(err) = creat_res {
        let _ = tx.rollback().await;
        error!("Creation of sensor table failed");
        anyhow::bail!(err)
    }

    // Setup data storage strategy

    let data_storage_res = register_sensor_data_storage(&sensor, tx.as_mut(), &state).await;

    if let Err(err) = data_storage_res {
        let _ = tx.rollback().await;
        error!(
            "Couldn't setup data storage for sensor with id {}!",
            sensor.id
        );
        anyhow::bail!(err);
    }

    // Setup permissions

    let perm_query = update_sensor_access(sensor.id, true, body.permissions, &state, &mut tx).await;

    if let Err(err) = perm_query {
        let _ = tx.rollback().await;
        error!("Couldn't set permissions for sensor with id {}!", sensor.id);
        anyhow::bail!(err);
    }

    tx.commit().await?;

    Ok(GenericUuidResponse {
        uuid: sensor.id.to_string(),
    })
}

/// Creates the data table for the specified sensor/sensor_group and adds the specified columns/ingest_mode to the schema table.
pub async fn create_sensor_data_table(id: uuid::Uuid, table_name: String, group_mode: bool, cols: &Vec<SensorColumn>, tx: &mut PgConnection) -> anyhow::Result<()> {
    if cols.is_empty() {
        return Err(AppError::bad_request("Columns can't be empty during sensor/group creation!").into());
    }

    // Create sensor data table
    // BE VERY CAREFUL WHEN CHANGING ANYTHING IN THIS STMT. CAN EASILY LEAD TO SQL INJECTIONS.
    let mut create_stmt = String::new();

    // If in group mode, create the separate sensor identifier for the data table
    let group_sensor_col = if group_mode { &format!("{} uuid NOT NULL REFERENCES sensor(id), ", GROUP_SENSOR_COL_NAME) } else { "" };

    // Define timestamp column and reject all manually provided future timestamps
    create_stmt.push_str(format!("CREATE TABLE {} ({}{} TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, CHECK({} <= CURRENT_TIMESTAMP)",
                                 table_name, group_sensor_col, TIME_COL_NAME, TIME_COL_NAME).as_str());

    for col in cols {
        if matches!(col.name.0.as_str(), TIME_COL_NAME | TIME_COL_ALIAS | GROUPED_TIME_COL_NAME | GROUP_SENSOR_COL_NAME) {
            return Err(AppError::bad_request(format!("Invalid column name! {}", col.name)).into());
        }

        create_stmt.push_str(", ");
        // col.name is raw user input so this must be escaped correctly!
        // col.val_type is converted from our enum so should be safe.
        create_stmt.push_str(format!("\"{}\" {}", &col.name, col.val_type.to_sql_type()).as_str());

        let query_result = sqlx::query(&format!(
            r#"INSERT INTO {} ({}, col_name, col_type, col_unit, col_ingest)
            VALUES ($1, $2, $3, $4, $5)
            "#, if group_mode { "sensor_group_schema" } else { "sensor_schema" },
            if group_mode { "group_id" } else { "sensor_id" })
        )
            .bind(id)
            .bind(col.name.to_string())
            .bind(col.val_type.to_sql_value())
            .bind(col.val_unit.to_string())
            .bind(col.val_ingest.to_sql_value())
            .execute(&mut *tx)
            .await
            .map_err(|err: sqlx::Error| err.to_string());

        if let Err(err) = query_result {
            error!("INSERT INTO schema table failed");
            anyhow::bail!(err)
        }
    }

    create_stmt.push_str(")");

    // Create actual data TABLE

    let query_result = sqlx::query(&create_stmt)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        error!("CREATE TABLE sensor... failed");
        anyhow::bail!(err)
    }

    // Group_mode: Add index on sensor_id in group table for efficient per-member queries
    // Single-mode: Add index on timestamp col for efficient DESC queries

    let index_query = if group_mode {
        format!("CREATE INDEX ON {} ({}, {} DESC)", table_name, GROUP_SENSOR_COL_NAME, TIME_COL_NAME)
    } else {
        format!("CREATE INDEX ON {} ({} DESC)", table_name, TIME_COL_NAME)
    };

    if let Err(err) = sqlx::query(&index_query)
        .execute(&mut *tx)
        .await
        .map_err(|e| e.to_string()) {
        error!("CREATE INDEX on group table failed");
        anyhow::bail!(err);
    }

    // Register data column ingest modes

    for col in cols {
        let col_ingest_res =
            register_sensor_col_ingest(&table_name, col.name.clone(), group_mode, col.val_ingest, tx.as_mut())
                .await;

        if let Err(err) = col_ingest_res {
            error!(
                "Couldn't setup data ingest mode '{:?}' for col '{}' of sensor '{}'!",
                col.val_ingest, col.name, id
            );
            anyhow::bail!(err);
        }
    }

    Ok(())
}

/* --------------------------------- Access Management --------------------------------------------- */

/// Retrieves a list of permissions the user has for the specified sensor.
pub async fn get_user_sensor_permissions(
    user_id: Option<uuid::Uuid>,
    sensor: &FullSensorInfo,
    state: &AppState,
) -> UserSensorPermissions {
    let user = match user_id {
        Some(u) => {
            let user = cache::request_user(u, &state).await;

            if user.is_none() {
                error!("User not found with id {}!", user_id.unwrap());
                return UserSensorPermissions::new();
            }

            user
        }
        None => None,
    };

    get_user_sensor_permissions_impl(user.as_ref(), sensor, state).await
}

/// Retrieves a list of permissions the user has for the specified sensor.
pub async fn get_user_sensor_permissions_impl(
    user: Option<&UserInfo>,
    sensor: &FullSensorInfo,
    state: &AppState,
) -> UserSensorPermissions {
    let mut permissions = UserSensorPermissions::new();

    // Owner has always full access
    if user.is_some() && sensor.is_owner(user.as_ref().map(|u| u.id).unwrap()) {
        permissions.add_all();

        return permissions;
    }

    // Get roles for the user, if a user is provided
    let mut user_roles = match user {
        Some(u) => u.roles.clone(),
        None => vec![],
    };

    // Add guest role for both, provided and anonymous users
    let Some(guest_role) = cache::request_role(ROLE_SYSTEM_GUEST, &state).await else {
        error!("Guest role not found, no permissions granted!");
        return permissions;
    };
    user_roles.push(guest_role.clone());

    for role in user_roles.iter() {
        // Admin has full permissions to sensor
        if role.is_admin() {
            permissions.add_all();

            return permissions;
        }

        // Iterate all sensor permissions and check matches

        for perm in sensor.permissions.iter() {
            if perm.role_id == role.id {
                if perm.allow_info {
                    permissions.add(UserSensorPerm::Info);
                }

                if perm.allow_read {
                    permissions.add(UserSensorPerm::Read);

                    if perm.role_id != guest_role.id {
                        // Guests can't create keys
                        permissions.add(UserSensorPerm::ApiKeyRead);
                    }
                }

                if perm.allow_write {
                    permissions.add(UserSensorPerm::Write);

                    if perm.role_id != guest_role.id {
                        // Guests can't create keys
                        permissions.add(UserSensorPerm::ApiKeyWrite);
                    }
                }
            }
        }
    }

    permissions
}

/// Updates access to the given sensor for a batched of defined DBOperations for specific roles.
/// If operation array is empty, all access to the sensor is removed for the roles.
/// Can only be called with a transaction that should be managed outside.
pub async fn update_sensor_access(
    sensor_id: uuid::Uuid,
    new_sensor: bool,
    permissions: Vec<SensorPermissionRequest>,
    state: &AppState,
    tx: &mut Transaction<'_, Postgres>,
) -> anyhow::Result<()> {
    let current_perm = match new_sensor {
        false => cache::request_sensor(sensor_id, &state).await.map_or(Vec::new(), |s| s.permissions),
        true => Vec::new()
    };

    let mut perm_changed = false;

    for permission in permissions {
        // The role is part of the request body
        let role = cache::request_role(permission.role_id, &state)
            .await
            .ok_or_else(|| AppError::bad_request(format!("Couldn't find role with id {}!", permission.role_id)))?;

        let mut allow_info = false;
        let mut allow_read = false;
        let mut allow_write = false;

        for op in permission.operations {
            match op {
                DBOperation::INFO => allow_info = true,
                DBOperation::READ => allow_read = true,
                DBOperation::WRITE => allow_write = true,
            }
        }

        // Fetch existing permission entry and check if anything changed -> skip otherwise

        let ex_perm = current_perm.iter().find(|p| p.role_id == role.id);
        if ex_perm.is_some() {
            let ex_perm = ex_perm.unwrap();

            if ex_perm.allow_info == allow_info
                && ex_perm.allow_read == allow_read
                && ex_perm.allow_write == allow_write
            {
                continue;
            }
        }

        perm_changed = true;

        if !allow_info && !allow_read && !allow_write {
            // No permissions left, remove whole permission entry

            let query_res =
                sqlx::query("DELETE FROM sensor_permissions WHERE sensor_id=$1 AND role_id=$2")
                    .bind(sensor_id)
                    .bind(role.id)
                    .execute(&mut **tx)
                    .await
                    .map_err(|err: sqlx::Error| err.to_string());

            if let Err(err) = query_res {
                error!(
                    "Couldn't remove permissions for sensor id {} and role id {}!",
                    sensor_id, role.id
                );
                anyhow::bail!(err)
            }
        } else {
            // Insert or update permissions

            let query_res = sqlx::query(
                r#"INSERT INTO sensor_permissions(sensor_id, role_id, allow_info, allow_read, allow_write)
            VALUES($1, $2, $3, $4, $5)
            ON CONFLICT (sensor_id, role_id)
            DO UPDATE SET
            allow_info = EXCLUDED.allow_info,
            allow_read = EXCLUDED.allow_read,
            allow_write = EXCLUDED.allow_write"#,
            )
            .bind(sensor_id)
            .bind(role.id)
            .bind(allow_info)
            .bind(allow_read)
            .bind(allow_write)
            .execute(&mut **tx)
            .await
            .map_err(|err: sqlx::Error| err.to_string());

            if let Err(err) = query_res {
                error!(
                    "Couldn't update permissions for sensor id {} and role id {}!",
                    sensor_id, role.id
                );
                anyhow::bail!(err)
            }
        }
    }

    // Check if the api keys which are related to this sensor are still valid for their users (VERY EXPENSIVE!)

    if perm_changed {
        let new_sensor = get_full_sensor_info(sensor_id, tx.as_mut()).await?;

        let _ = validate_api_keys(Some(new_sensor), None, &state, tx.as_mut()).await?;
    }

    Ok(())
}

/* ------------------------------------------------ API Keys ------------------------------------------------------------ */

/// Returns api keys for the specified sensor and the specified user.
pub async fn get_api_keys(
    sensor_id: uuid::Uuid,
    user_id: uuid::Uuid,
    state: &AppState,
) -> anyhow::Result<Vec<ApiKey>> {
    let query_res =
        sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE sensor_id=$1 AND user_id=$2")
            .bind(sensor_id)
            .bind(user_id)
            .fetch_all(&state.db)
            .await;

    match query_res {
        Ok(keys) => Ok(keys),
        Err(err) => {
            error!(
                "Couldn't fetch api_keys for sensor {} and user {}!",
                sensor_id, user_id
            );
            anyhow::bail!(err);
        }
    }
}

/// Returns a specific api key by id.
pub async fn get_api_key(key_id: uuid::Uuid, state: &AppState) -> anyhow::Result<ApiKey> {
    let query_res = sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE id=$1")
        .bind(key_id)
        .fetch_one(&state.db)
        .await;

    match query_res {
        Ok(key) => Ok(key),
        Err(err) => {
            error!("Couldn't fetch api_key with id {}!", key_id);
            anyhow::bail!(err);
        }
    }
}

/// Creates a new api key for the specified user and sensor.
pub async fn create_api_key(
    sensor_id: uuid::Uuid,
    user_id: uuid::Uuid,
    request: CreateApiKeyRequest,
    state: &AppState,
) -> anyhow::Result<ApiKey> {
    if request.operation != DBOperation::READ && request.operation != DBOperation::WRITE {
        return Err(AppError::bad_request("Invalid DB operation for api key!").into());
    }

    let new_key = ApiKey {
        id: uuid::Uuid::new_v4(),
        user_id,
        sensor_id,
        name: request.name,
        operation: request.operation,
    };

    let query_result = sqlx::query("INSERT INTO api_keys VALUES($1, $2, $3, $4, $5)")
        .bind(&new_key.id)
        .bind(&new_key.user_id)
        .bind(&new_key.sensor_id)
        .bind(&new_key.name)
        .bind(&new_key.operation.as_str())
        .execute(&state.db)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        error!(
            "Couldn't create api key for sensor id {} and user id {}!",
            sensor_id, user_id
        );
        anyhow::bail!(err);
    }

    Ok(new_key)
}

/// Deletes api keys by id.
pub async fn delete_api_keys(
    keys: Vec<uuid::Uuid>,
    con: &mut PgConnection,
    _state: &AppState,
) -> anyhow::Result<()> {
    let mut query_builder: QueryBuilder<Postgres> =
        QueryBuilder::new("DELETE FROM api_keys WHERE id IN ( ");

    let mut separated = query_builder.separated(", ");

    for (index, key) in keys.iter().enumerate() {
        separated.push(format!("${}", (index + 1)));
        separated.push_bind(key);
    }

    separated.push_unseparated(")");

    let query = query_builder.build();

    let query_result = query
        .execute(&mut *con)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        error!("Couldn't delete api keys {:?}!", keys);
        anyhow::bail!(err)
    }

    for key in keys.iter() {
        cache::purge_api_key(*key, _state);
    }

    Ok(())
}

/// Checks if the api keys for the specified user and/or sensor can still be access by the respective users.
/// This function is utilized after user-sensor-permissions where modified in any way (should pass modified user/sensor).
/// Including: Role revoked from user (or role deleted), sensor-permissions modified.
pub async fn validate_api_keys(
    sensor: Option<FullSensorInfo>,
    user: Option<UserInfo>,
    state: &AppState,
    ex: &mut PgConnection,
) -> anyhow::Result<()> {
    // Build query to get all affected keys, depending on input sensor, user

    let query = match (&sensor, &user) {
        (Some(sens), Some(us)) => {
            sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE sensor_id=$1 AND user_id=$2")
                .bind(sens.id)
                .bind(us.id)
                .fetch_all(&mut *ex)
                .await
        }
        (Some(sens), None) => {
            sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE sensor_id=$1")
                .bind(sens.id)
                .fetch_all(&mut *ex)
                .await
        }
        (None, Some(us)) => {
            sqlx::query_as::<_, ApiKey>("SELECT * FROM api_keys WHERE user_id=$1")
                .bind(us.id)
                .fetch_all(&mut *ex)
                .await
        }
        _ => anyhow::bail!("Invalid parameters for sensor_access_change!"),
    };

    // Fetch all desired api keys from DB

    let query_res = query.map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_res {
        error!(
            "Couldn't fetch api keys for sensor {:?} and user {:?}!",
            sensor, user
        );
        anyhow::bail!(err)
    }

    // Check for each key, if the user can still access the sensor (Might be very expensive for many existing keys!)
    // This partially fetches data from cache or takes the provided user/sensor.
    // The latter case is important in case super function call has modified user/sensor data.

    let mut keys_to_delete: Vec<uuid::Uuid> = Vec::new();

    for key in query_res.unwrap() {
        let u = match &user {
            Some(us) => Some(us.to_owned()),
            None => cache::request_user(key.user_id, &state).await,
        };

        if u.is_none() {
            anyhow::bail!("Couldn't get user {} for api_key {}!", key.user_id, key.id)
        }

        let s = match &sensor {
            Some(us) => Some(us.to_owned()),
            None => cache::request_sensor(key.sensor_id, &state).await,
        };

        if s.is_none() {
            anyhow::bail!(
                "Couldn't get sensor {} for api_key {}!",
                key.sensor_id,
                key.id
            )
        }

        let permissions =
            get_user_sensor_permissions_impl(u.as_ref(), s.as_ref().unwrap(), &state).await;

        let perm = match key.operation {
            DBOperation::READ => UserSensorPerm::Read,
            DBOperation::WRITE => UserSensorPerm::Write,
            _ => anyhow::bail!("Invalid operation for api_key {}!", key.id),
        };

        if !permissions.has(perm) {
            keys_to_delete.push(key.id);
        }
    }

    // Remove invalidated keys (if any)

    if !keys_to_delete.is_empty() {
        let res = delete_api_keys(keys_to_delete.clone(), &mut *ex, state).await;

        if res.is_err() {
            error!("Couldn't delete API keys {:?}!", keys_to_delete);
            anyhow::bail!("Error on deleting api keys during permission edit!")
        }
    }

    Ok(())
}
