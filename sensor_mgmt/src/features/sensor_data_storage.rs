use anyhow::Result;
use serde_derive::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::PgConnection;
use utoipa::ToSchema;

use crate::database::models::sensor::FullSensorInfo;
use crate::features::cache;
use crate::state::AppState;
use crate::utils::AppError;
// ------------------------------------------ Initialize -------------------------------------------

const DEFAULT_OBJ: DefaultSDS = DefaultSDS;
const RING_BUFFER_COUNT_OBJ: RingBufferCountSDS = RingBufferCountSDS;
const RING_BUFFER_INTERVAL_OBJ: RingBufferIntervalSDS = RingBufferIntervalSDS;

// Workaround, since async traits are not fully supported right now! :(

pub async fn register_sensor_data_storage(
    sensor: &FullSensorInfo,
    ex: &mut PgConnection,
    state: &AppState
) -> Result<()> {
    match sensor.storage_type {
        SensorDataStorageType::Default => DEFAULT_OBJ.on_initialize(sensor, ex, state).await,
        SensorDataStorageType::RingBufferCount => {
            RING_BUFFER_COUNT_OBJ.on_initialize(sensor, ex, state).await
        }
        SensorDataStorageType::RingBufferInterval => {
            RING_BUFFER_INTERVAL_OBJ.on_initialize(sensor, ex, state).await
        }
    }
}

/// Unregister current storage mode handling for the sensor.
/// If sensor is in group mode, the trigger are only removed if no other sensor in group needs them.
pub async fn unregister_sensor_data_storage(
    sensor: &FullSensorInfo,
    ex: &mut PgConnection,
    state: &AppState
) -> Result<()> {
    if sensor.group_id.is_none() {
        return remove_sensor_data_storage(&sensor.get_table_name(), ex).await;
    }

    // Fetches all sensors of group and validates that no other sensor needs this trigger anymore

    let group_id = sensor.group_id.unwrap();
    let group = cache::request_group(group_id, state)
        .await
        .ok_or_else(|| AppError::internal(format!("Group {} of sensor {} not found", group_id, sensor.id)))?;

    let mut still_required = false;

    for member_id in &group.members {
        let group_sens = cache::request_sensor(*member_id, state).await
            .ok_or_else(|| anyhow::anyhow!("Sensor {} not found", member_id))?;

        if group_sens.storage_type != SensorDataStorageType::Default && group_sens.id != sensor.id {
            still_required = true;

            break;
        }
    }

    if still_required {
        return Ok(());
    }

    remove_sensor_data_storage(&group.get_table_name(), ex).await
}

/// Complete removal of the existing storage mode handling for the sensor/group data table.
pub async fn remove_sensor_data_storage(
    tbl_name: &str,
    ex: &mut PgConnection,
) -> Result<()> {
    sqlx::query("select drop_storage_mode_trigger($1);")
        .bind(tbl_name)
        .execute(&mut *ex)
        .await?;

    Ok(())
}

// -------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Hash, Eq, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum SensorDataStorageType {
    Default = 0,            // Unlimited storage of tuples
    RingBufferCount = 1,    // Only stores the last x amount of tuples
    RingBufferInterval = 2, // Only stores tuples of the last x minutes
}

trait SensorDataStorageStrategy {
    /// Called when this strategy is registered for a sensor.
    async fn on_initialize(&self, sensor: &FullSensorInfo, ex: &mut PgConnection, state: &AppState) -> Result<()>;
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct SensorDataStorageCfg {
    pub variant: SensorDataStorageType,
    pub params: Option<Map<String, Value>>,
}

/// Sets up the database trigger depending on whether sensor is in group more or solo mode.
async fn create_generic_trigger(sensor: &FullSensorInfo, ex: &mut PgConnection, state: &AppState) -> Result<()> {
    if sensor.group_id.is_none() {
        sqlx::query("select create_storage_mode_trigger($1, $2);")
            .bind(sensor.get_table_name())
            .bind(sensor.id)
            .execute(&mut *ex)
            .await?;
    } else {
        let group_id = sensor.group_id.unwrap();
        let group = cache::request_group(group_id, &state)
            .await
            .ok_or_else(|| AppError::internal(format!("Group {} of sensor {} not found", group_id, sensor.id)))?;

        sqlx::query("select create_group_storage_mode_trigger($1);")
            .bind(group.get_table_name())
            .execute(&mut *ex)
            .await?;
    }

    Ok(())
}

// -------------------------------------------- Default --------------------------------------------

struct DefaultSDS;

impl SensorDataStorageStrategy for DefaultSDS {
    async fn on_initialize(&self, sensor: &FullSensorInfo, ex: &mut PgConnection, state: &AppState) -> Result<()> {
        let params = sensor.storage_params.clone();
        if params.is_some() && params.unwrap().len() != 0 {
            return Err(AppError::bad_request("Wrong params! Should be None or length 0 params!").into());
        }

        unregister_sensor_data_storage(&sensor, ex, state).await?;

        Ok(())
    }
}

// --------------------------------------- Ring Buffer Count ---------------------------------------

struct RingBufferCountSDS;

/// Creates a DB trigger for managing the ring buffer count.
/// Expected params: {"count": 10}
impl SensorDataStorageStrategy for RingBufferCountSDS {
    async fn on_initialize(&self, sensor: &FullSensorInfo, ex: &mut PgConnection, state: &AppState) -> Result<()> {
        let params = match sensor.storage_params.clone() {
            None => return Err(AppError::bad_request("Invalid params! Missing params map!").into()),
            Some(v) => v,
        };

        if params.len() != 1 {
            return Err(AppError::bad_request("Invalid params! Expected only the 'count' key!").into());
        }

        let count = match params.get("count") {
            None => return Err(AppError::bad_request("Invalid params! Could not find the 'count' key!").into()),
            Some(v) => v,
        };

        if !count.is_i64() || count.as_i64().unwrap() <= 0 {
            return Err(AppError::bad_request("Invalid params! Count value is not an integer >= 0!").into());
        }

        create_generic_trigger(sensor, ex, state).await
    }
}

// -------------------------------------- Ring Buffer Interval -------------------------------------

struct RingBufferIntervalSDS;

/// Creates a DB trigger for managing the ring buffer interval.
/// Expected params: {"interval": 42.42} in minutes
impl SensorDataStorageStrategy for RingBufferIntervalSDS {
    async fn on_initialize(&self, sensor: &FullSensorInfo, ex: &mut PgConnection, state: &AppState) -> Result<()> {
        let params = match sensor.storage_params.clone() {
            None => return Err(AppError::bad_request("Invalid params! Missing params map!").into()),
            Some(v) => v,
        };

        if params.len() != 1 {
            return Err(AppError::bad_request("Invalid params! Expected only the 'interval' key!").into());
        }

        let interval = match params.get("interval") {
            None => return Err(AppError::bad_request("Invalid params! Could not find the 'interval' key!").into()),
            Some(v) => v,
        };

        if !interval.is_i64() && !interval.is_f64() {
            return Err(AppError::bad_request("Invalid params! interval must be a number!").into());
        }

        create_generic_trigger(sensor, ex, state).await
    }
}

/* ------------------------------------------------ Tests ------------------------------------------------------------ */

#[cfg(test)]
pub mod tests {
    use crate::database::models::sensor::ColumnType;
    use crate::database::{data_db, sensor_db};
    use crate::features::cache;
    use crate::features::sensor_data_storage::{SensorDataStorageCfg, SensorDataStorageType};
    use crate::handler::models::requests::{DataLoadRequestParams, EditSensorRequest};
    use crate::state::AppState;
    use crate::test::sensors::tests::TestSensors;
    use crate::test::utils::tests::{create_test_app, sensor_variant_tests};
    use actix_http::body::BoxBody;
    use actix_http::Request;
    use actix_web::dev::{Service, ServiceResponse};
    use serde_json::json;
    use sqlx::PgPool;
    use tokio::time;

    fn edit_sensor_req(storage: SensorDataStorageCfg) -> EditSensorRequest {
        EditSensorRequest {
            name: "NewName".to_string(),
            description: Some("My new sensor!".to_string()),
            position: Some((50.0, 10.0)),
            permissions: vec![],
            columns: None,
            storage,
        }
    }

    sensor_variant_tests!(
        test_default, test_default_grouped => test_default_body,
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    );

    async fn test_default_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                               state: AppState, test_sens: TestSensors) {
        // Perform data storage change

        // Invalid param
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: json!({"ff": 10}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Valid params
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: json!({}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_ok());
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: None
            }),
            &state
        )
        .await
        .is_ok());

        // Valid change

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: None,
            }),
            &state,
        )
        .await
        .unwrap();

        // Validate retrieval from db
        let sensor = cache::request_sensor(test_sens.public.id, &state)
            .await
            .unwrap();
        assert_eq!(sensor.storage_type, SensorDataStorageType::Default);
        assert_eq!(sensor.storage_params, None);

        test_sens
            .public
            .add_incrementing_sensor_data(15, 0, 0, false, None, &app)
            .await;

        // Check if all data remains

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();
        assert_eq!(elms.len(), 15);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                0 + index as i64
            );
        }
    }

    sensor_variant_tests!(
        test_ring_buffer_count, test_ring_buffer_count_grouped => test_ring_buffer_count_body,
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    );

    async fn test_ring_buffer_count_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                         state: AppState, test_sens: TestSensors) {
        test_sens
            .public
            .add_incrementing_sensor_data(10, 0, 0, false, None, &app)
            .await;

        // Perform data storage change

        // Invalid param
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"asd": 10}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Wrong param val
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": "123"}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 1234.1234}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // To many params
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 10, "prop": "value"}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Valid change

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 10}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        // Validate retrieval from db
        let sensor = cache::request_sensor(test_sens.public.id, &state)
            .await
            .unwrap();
        assert_eq!(sensor.storage_type, SensorDataStorageType::RingBufferCount);
        assert_eq!(
            sensor.storage_params,
            json!({"count": 10}).as_object().cloned()
        );

        test_sens
            .public
            .add_incrementing_sensor_data(15, 0, 0, false, None, &app)
            .await;

        // Check if only the last 10 tuples are present (according to strategy)

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();

        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 10);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                5 + index as i64
            );
        }

        // Increase limit to 15 tuples and add new tuples

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 15}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        test_sens
            .public
            .add_incrementing_sensor_data(15, 15, 0, false, None, &app)
            .await;

        // Check if only the last 15 tuples are present (according to strategy)

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();

        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 15);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                15 + index as i64
            );
        }
    }

    sensor_variant_tests!(
        test_ring_buffer_range, test_ring_buffer_range_grouped => test_ring_buffer_range_body,
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    );

    async fn test_ring_buffer_range_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                         state: AppState, test_sens: TestSensors) {
        test_sens
            .public
            .add_incrementing_sensor_data(10, 0, 0, false, None, &app)
            .await;

        // Perform data storage change

        // Invalid param
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"asdc": 10}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Wrong type for interval value -- should fail

        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": "123"}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Valid type and value for param interval -- should work

        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": 123}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_ok());

        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": 123.123}).as_object().cloned()
            }),
            &state
        )
        .await
        .is_ok());

        // To many params
        assert!(sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": 10, "prop": "value"})
                    .as_object()
                    .cloned()
            }),
            &state
        )
        .await
        .is_err());

        // Valid change

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": 600.0 / 60_000.0}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        // Validate retrieval from db
        let sensor = cache::request_sensor(test_sens.public.id, &state)
            .await
            .unwrap();
        assert_eq!(
            sensor.storage_type,
            SensorDataStorageType::RingBufferInterval
        );
        assert_eq!(
            sensor.storage_params,
            json!({"interval": 600.0 / 60_000.0}).as_object().cloned()
        );

        // Tuples that will be evicted
        test_sens
            .public
            .add_incrementing_sensor_data(6, 0, 10, true, None, &app)
            .await;
        // Clear delay to avoid fluctuation in runtimes
        time::sleep(time::Duration::from_millis(600)).await;
        // Tuples we will keep (interval of 600ms)
        test_sens
            .public
            .add_incrementing_sensor_data(6, 6, 10, true, None, &app)
            .await;

        // Check if only the last 6 tuples are present

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();

        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 6);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                6 + index as i64
            );
        }

        // Adapt to accep twice as many tuples (12)

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval":  1_200.0 / 60_000.0
                })
                .as_object()
                .cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        // Add more tuples

        // Clear delay to avoid fluctuation in runtimes
        time::sleep(time::Duration::from_millis(1_200)).await;
        // Tuples we will keep (interval of 1200ms)
        test_sens
            .public
            .add_incrementing_sensor_data(12, 12, 10, true, None, &app)
            .await;

        // Check if only the last 12 tuples are present

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();

        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 12);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                12 + index as i64
            );
        }
    }

    sensor_variant_tests!(
        test_strategy_switch, test_strategy_switch_grouped => test_strategy_switch_body,
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    );

    async fn test_strategy_switch_body(app: impl Service<Request, Response=ServiceResponse<BoxBody>, Error=actix_web::Error>,
                                       state: AppState, test_sens: TestSensors) {
        test_sens
            .public
            .add_incrementing_sensor_data(10, 0, 0, false, None, &app)
            .await;

        // --- Switch from Default to Count ---

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferCount,
                params: json!({"count": 10}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        test_sens
            .public
            .add_incrementing_sensor_data(15, 0, 0, false, None, &app)
            .await;

        // Check if only the last 10 tuples are present (according to strategy)

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();
        assert_eq!(elms.len(), 10);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                5 + index as i64
            );
        }

        // --- Switch from Count to Interval ---

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::RingBufferInterval,
                params: json!({"interval": 600.0 / 60_000.0}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        // Strategy switch should not affect previous tuples immediately
        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();
        assert_eq!(elms.len(), 10);

        // Add new data, evicting old

        // Tuples that will be evicted
        test_sens
            .public
            .add_incrementing_sensor_data(6, 15, 10, true, None, &app)
            .await;
        // Clear delay to avoid fluctuation in runtimes
        time::sleep(time::Duration::from_millis(600)).await;
        // Tuples we will keep (interval of 600ms)
        test_sens
            .public
            .add_incrementing_sensor_data(6, 21, 10, true, None, &app)
            .await;

        // Check if only the last 6 tuples are present

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();
        assert_eq!(elms.len(), 6);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                21 + index as i64
            );
        }

        // --- Switch from Interval to Default ---

        sensor_db::edit_sensor(
            test_sens.public.id,
            edit_sensor_req(SensorDataStorageCfg {
                variant: SensorDataStorageType::Default,
                params: json!({}).as_object().cloned(),
            }),
            &state,
        )
        .await
        .unwrap();

        // Check if previous tuples remain + new ones

        test_sens
            .public
            .add_incrementing_sensor_data(10, 27, 0, false, None, &app)
            .await;

        let data = data_db::get_data(
            test_sens.public.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();
        assert_eq!(elms.len(), 16);

        for (index, elm) in elms.iter().enumerate() {
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get(
                        test_sens
                            .public
                            .columns
                            .iter()
                            .find(|e| e.val_type == ColumnType::INT)
                            .unwrap()
                            .name
                            .0
                            .as_str()
                    )
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                21 + index as i64
            );
        }
    }
}
