use crate::database::models::db_structs::SanitizedString;
use crate::database::models::sensor::{ColumnIngest, ColumnType, TIME_COL_NAME};
use crate::database::models::sensor_group::{SensorGroupInfo, ShortGroupInfo, GROUP_SENSOR_COL_NAME};
use crate::handler::models::requests::{AddSensorToGroupDataMigrationMode, AddSensorToGroupRequest, CreateSensorGroupRequest, DataLoadRequestParams, EditSensorGroupRequest};
use crate::handler::models::responses::GenericUuidResponse;
use crate::state::AppState;
use crate::utils::AppError;
use log::error;
use sqlx::{PgConnection, Row};
use uuid::Uuid;
use crate::database::data_db;
use crate::database::sensor_db::{create_sensor_data_table, delete_sensor_data_table, edit_sensor_data_table, get_sensor_data_columns};
use crate::features::cache;
use crate::features::sensor_col_ingest::set_sensor_col_ingest_enabled;
use crate::features::sensor_data_storage::register_sensor_data_storage;

/* -------------------------------------------- Read ----------------------------------------------- */

/// Returns all groups (id + name) — cheap overview without columns.
pub async fn get_group_overview(state: &AppState) -> anyhow::Result<Vec<ShortGroupInfo>> {
    //TODO: Should we cache this as well?
    let groups = sqlx::query_as::<_, ShortGroupInfo>("SELECT id, name FROM sensor_group;")
        .fetch_all(&state.db)
        .await
        .unwrap_or_default();
    Ok(groups)
}

/// Retrieve the complete information about a sensor group from the database and return it
/// in the form of a SensorGroupInfo object. Should only be called from the cache and not directly.
pub async fn get_full_sensor_group_info(
    group_id: Uuid,
    conn: &mut PgConnection,
) -> anyhow::Result<SensorGroupInfo> {
    // Retrieve the general information from the sensor group table

    let group_info = match sqlx::query(
        r#"
        SELECT id, name, description, owner
        FROM sensor_group s
        WHERE s.id = $1"#)
    .bind(group_id)
    .fetch_one(&mut *conn)
    .await {
        Ok(info) => info,
        Err(err) => {
            tracing::error!("Information for sensor group {} not found!", group_id);
            anyhow::bail!(err)
        }
    };

    let name = group_info.get("name");
    let description = group_info.get("description");
    let owner: Option<Uuid> = group_info.get("owner");

    // Retrieve schema information for the group

    let columns = match get_sensor_data_columns(group_id, true, conn).await {
        Ok(cols) => cols,
        Err(err) => {
            tracing::error!("Schema information for sensor group {} not found!", group_id);
            anyhow::bail!(err)
        }
    };

    // Retrieve current members

    let members: Vec<Uuid> = match sqlx::query_scalar("SELECT id FROM sensor WHERE group_id = $1")
    .bind(group_id)
    .fetch_all(&mut *conn)
    .await {
        Ok(member) => member,
        Err(err) => {
            tracing::error!("Couldn't retrieve members for sensor group {}!", group_id);
            anyhow::bail!(err)
        }
    };

    Ok(SensorGroupInfo {
        id: group_id,
        name,
        description,
        owner,
        columns,
        members
    })
}

/* -------------------------------------------- Create --------------------------------------------- */

/// Creates a new sensor group: inserts metadata, schema, creates the shared data table
pub async fn create_group(
    body: CreateSensorGroupRequest,
    user_id: Option<Uuid>,
    state: &AppState,
) -> anyhow::Result<GenericUuidResponse> {
    let group = SensorGroupInfo {
        id: Uuid::new_v4(),
        name: body.name,
        description: body.description,
        owner: user_id.map(|u| u),
        columns: body.columns,
        members: vec![],
    };

    let mut tx = state.db.begin().await?;

    let query_result = sqlx::query(
        r#"INSERT INTO sensor_group (id, name, description, owner)
        VALUES ($1, $2, $3, $4)"#,
    )
        .bind(group.id)
        .bind(group.name.clone())
        .bind(group.description.clone())
        .bind(group.owner)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        error!("INSERT INTO sensor group failed");
        anyhow::bail!(err)
    }

    // Create actual sensor table and its columns entries in the sensor_schema + ingest modes

    let creat_res = create_sensor_data_table(group.id, group.get_table_name(), true, &group.columns, tx.as_mut()).await;
    if let Err(err) = creat_res {
        let _ = tx.rollback().await;
        error!("Creation of sensor group table failed");
        anyhow::bail!(err)
    }

    // Storage strategy registration is up to the sensors when they join a group!
    // No permission management here since this remains at the sensors

    tx.commit().await?;

    Ok(GenericUuidResponse {
        uuid: group.id.to_string(),
    })
}

/* --------------------------------------------- Edit ---------------------------------------------- */

/// Edit an existing sensor group.
pub async fn edit_group(
    group_id: Uuid,
    body: EditSensorGroupRequest,
    state: &AppState,
) -> anyhow::Result<()> {
    let group = cache::request_group(group_id, state)
        .await
        .ok_or_else(|| AppError::not_found(format!("Group {} not found", group_id)))?;

    let mut tx = state.db.begin().await?;

    let query_result =
        sqlx::query(r#"UPDATE sensor_group SET name=$1, description=$2 WHERE id=$3"#)
            .bind(body.name)
            .bind(body.description)
            .bind(group.id)
            .execute(&mut *tx)
            .await
            .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        tracing::error!("UPDATE of sensor group {} failed", group.id);
        anyhow::bail!(err)
    }

    // Edit columns (if changed)

    if let Some(columns) = &body.columns {
        let edit_res = edit_sensor_data_table(group.id, group.get_table_name(), true, &group.columns, columns, tx.as_mut()).await;

        if let Err(err) = edit_res {
            let _ = tx.rollback().await;
            tracing::error!("Edit of columns for sensor group {} failed", group.id);
            return Err(err); // Keep the error intact (might be a bad request)
        }
    }

    tx.commit().await?;

    cache::purge_group(group.id, state);

    // Grouped sensors derive their columns from the group

    if body.columns.is_some() {
        for member in group.members.iter() {
            cache::purge_sensor(*member, state);
        }
    }

    Ok(())
}

/* -------------------------------------------- Delete --------------------------------------------- */

/// Delete an existing sensor group. Only valid if group has no current members!
pub async fn delete_group(group_id: Uuid, state: &AppState) -> anyhow::Result<()> {
    // Check, if group even exists.

    let group = cache::request_group(group_id, state)
        .await
        .ok_or_else(|| AppError::not_found(format!("Group {} not found", group_id)))?;

    // Check, if group still has members.

    if !group.members.is_empty() {
        return Err(AppError::bad_request(format!("Can't remove group {} since it still has some members!", group.id)).into());
    }

    let mut tx = state.db.begin().await?;

    // First, delete the data table and schema information

    let delete_res = delete_sensor_data_table(group.id, group.get_table_name(), true, &group.columns, tx.as_mut()).await;
    if let Err(err) = delete_res {
        let _ = tx.rollback().await;
        error!("Deletion of data table for sensor group {} failed!", group.id);
        anyhow::bail!(err)
    }

    // Finally remove entry from the group table.

    let query_result = sqlx::query(r#"DELETE FROM sensor_group WHERE id = $1"#)
        .bind(group.id)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = query_result {
        let _ = tx.rollback().await;
        anyhow::bail!(err)
    }

    tx.commit().await?;

    cache::purge_group(group.id, state);

    Ok(())
}

/* -------------------------------------------- Members -------------------------------------------- */

/// Assigns an existing sensor to a group. The sensor must have no current group.
/// This function supports two modes: Migration of old data and Deletion of old data.
/// For the migration, the sensor schema must match the group schema.
/// For the purge, the schema can differ.
/// ################################################################################################
/// !!! During purge, existing sensor data will be dropped as its own data table is removed !!!
/// ################################################################################################
pub async fn add_sensor_to_group(
    req: AddSensorToGroupRequest,
    group_id: Uuid,
    state: &AppState,
) -> anyhow::Result<()> {
    let group = cache::request_group(group_id, state)
        .await
        .ok_or_else(|| AppError::not_found(format!("Group {} not found", group_id)))?;

    let mut sensor = cache::request_sensor(req.sensor_id, state)
        .await
        .ok_or_else(|| AppError::not_found(format!("Sensor {} not found", req.sensor_id)))?;

    if sensor.group_id.is_some() {
        return Err(AppError::bad_request(format!("Sensor {} already is member of a group!", sensor.id)).into());
    }

    let mut tx = state.db.begin().await?;

    // Add the sensor to the group. Must happen before potential data migrations, since the storage
    // mode trigger of the group table relies on the group_id to only affect this sensor's tuples!

    let update_res = sqlx::query("UPDATE sensor SET group_id = $1 WHERE id = $2")
        .bind(group.id)
        .bind(sensor.id)
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = update_res {
        let _ = tx.rollback().await;
        error!("Adding sensor {} to group {} failed!", sensor.id, group.id);
        anyhow::bail!(err)
    }

    // Check if sensor has any existing data (if purge flag is not set)

    if req.data_migration.is_none() {
        let mut load_data = DataLoadRequestParams::default_desc();
        load_data.limit = Some(1);

        let existing_data = data_db::get_data(sensor.id, load_data, state).await?;
        let has_existing_data = existing_data.as_array().is_some_and(|a| !a.is_empty());

        if has_existing_data {
            let _ = tx.rollback().await;
            return Err(AppError::bad_request(format!("Sensor {} still contains existing data and purge flag was not set!", sensor.id)).into());
        }
    } else if req.data_migration.is_some_and(|m| m == AddSensorToGroupDataMigrationMode::MIGRATE) {
        // Check if the sensor schema matches the group schema (name + datatype + ingest mode per column)

        let mut sensor_schema: Vec<(&SanitizedString, ColumnType, ColumnIngest)> =
            sensor.columns.iter().map(|c| (&c.name, c.val_type, c.val_ingest)).collect();
        let mut group_schema: Vec<(&SanitizedString, ColumnType, ColumnIngest)> =
            group.columns.iter().map(|c| (&c.name, c.val_type, c.val_ingest)).collect();

        sensor_schema.sort_by(|a, b| a.0.0.cmp(&b.0.0));
        group_schema.sort_by(|a, b| a.0.0.cmp(&b.0.0));

        if sensor_schema != group_schema {
            let _ = tx.rollback().await;
            return Err(AppError::bad_request(format!("Schema of sensor {} does not match schema of group {} - can't migrate data!", sensor.id, group.id)).into());
        }

        // #######################################################################
        // Copy the sensor's data into the group table before it is dropped below.
        // !!! Might be expensive if the data table is huge !!!
        // #######################################################################

        let group_tbl = group.get_table_name();

        // Disable ingest modes before copying data to avoid re-applying ingest modes again

        for col in &group.columns {
            if let Err(err) = set_sensor_col_ingest_enabled(&group_tbl, col, false, tx.as_mut()).await {
                let _ = tx.rollback().await;
                error!("Couldn't disable ingest mode of column {} for group {}!", col.name, group.id);
                anyhow::bail!(err)
            }
        }

        // Copy the actual data

        let cols_sql = sensor.columns.iter().map(|c| format!("\"{}\"", c.name)).collect::<Vec<_>>().join(", ");

        let migrate_stmt = format!(
            r#"INSERT INTO {} ({}, {}, {}) SELECT $1, {}, {} FROM {}"#,
            group_tbl,
            GROUP_SENSOR_COL_NAME,
            TIME_COL_NAME,
            cols_sql,
            TIME_COL_NAME,
            cols_sql,
            sensor.get_table_name()
        );

        let migrate_res = sqlx::query(&migrate_stmt)
            .bind(sensor.id)
            .execute(tx.as_mut())
            .await
            .map_err(|err: sqlx::Error| err.to_string());

        if let Err(err) = migrate_res {
            let _ = tx.rollback().await;
            error!("Migrating data from sensor {} into group {} failed!", sensor.id, group.id);
            anyhow::bail!(err)
        }

        // Activate ingest modes again

        for col in &group.columns {
            if let Err(err) = set_sensor_col_ingest_enabled(&group_tbl, col, true, tx.as_mut()).await {
                let _ = tx.rollback().await;
                error!("Couldn't re-enable ingest mode of column {} for group {}!", col.name, group.id);
                anyhow::bail!(err)
            }
        }
    }

    // #############################################################################################
    // Remove the existing sensor data table and schema table entry -> !!!! Will clear ALL data !!!!
    // #############################################################################################

    let delete_res = delete_sensor_data_table(sensor.id, sensor.get_table_name(), false, &sensor.columns, tx.as_mut()).await;
    if let Err(err) = delete_res {
        let _ = tx.rollback().await;
        error!("Deletion of data table for sensor {} failed!", sensor.id);
        anyhow::bail!(err)
    }

    // Update in-memory state to return correct table name with get_table_name calls in storage mode setup

    sensor.group_id = Some(group.id);

    // Register previously configured storage mode for the now grouped sensor

    let storage_res = register_sensor_data_storage(&sensor, tx.as_mut(), &state).await;
    if let Err(err) = storage_res {
        let _ = tx.rollback().await;
        error!("Couldn't setup data storage for sensor with id {}!", sensor.id);
        anyhow::bail!(err);
    }

    tx.commit().await?;

    // Sensor membership changed
    cache::purge_sensor(sensor.id, state);
    cache::purge_group(group.id, state);

    Ok(())
}