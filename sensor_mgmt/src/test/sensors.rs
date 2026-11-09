#[cfg(test)]
pub mod tests {
    use crate::database::models::api_key::ApiKey;
    use crate::database::models::db_structs::DBOperation;
    use crate::database::models::db_structs::SanitizedString;
    use crate::database::models::role::ROLE_SYSTEM_GUEST;
    use crate::database::models::sensor::{ColumnIngest, ColumnType, SensorColumn};
    use crate::database::{data_db, sensor_db, sensor_group_db, user_db};
    use crate::features::cache;
    use crate::features::config::TIMESTAMP_FORMAT;
    use crate::features::sensor_data_storage::{SensorDataStorageCfg, SensorDataStorageType};
    use crate::features::user_sens_perm::UserSensorPerm;
    use crate::handler::models::requests::{AddSensorToGroupRequest, CreateApiKeyRequest, CreateSensorGroupRequest, DataLoadRequestParams, EditSensorColumn, SensorDataIngestEntry};
    use crate::handler::models::requests::{CreateSensorRequest, SensorPermissionRequest};
    use crate::state::AppState;
    use crate::test::roles::tests::{TEST_ROLE, TEST_SYS_ROLE};
    use crate::test::users::tests::{ANNE, JOHN};
    use crate::test::utils::tests::execute_request;
    use actix_http::Request;
    use actix_web::body::BoxBody;
    use actix_web::dev::Service;
    use actix_web::dev::ServiceResponse;
    use actix_web::http::Method;
    use actix_web::http::StatusCode;
    use chrono::{NaiveDateTime, Utc};
    use serde_json::{json, Value};
    use std::ops::Sub;
    use std::sync::Arc;
    use uuid::Uuid;

    pub struct TestSensor {
        // Will be populated once created
        pub id: Option<Uuid>,
        pub name: String,
        pub owner: Option<Uuid>,
        pub permissions: Vec<SensorPermissionRequest>,
        pub cols: Vec<SensorColumn>,
    }

    #[derive(Debug, Clone)]
    pub struct TestSensorGroup {
        // Will be populated once created
        pub id: Uuid,
        pub name: String,
        pub description: Option<String>,
        pub owner: Uuid,
        pub cols: Vec<SensorColumn>,
        pub members: Vec<TestSensorNew>,
    }

    impl TestSensorGroup {
        /// Adds a dummy sensor to this group and generates some random data points.
        pub async fn add_dummy_sensor_with_data(&mut self, amount: usize, storage_mode: SensorDataStorageCfg, state: &AppState) -> TestSensorNew {
            let create_req = CreateSensorRequest {
                name: Uuid::new_v4().to_string(),
                position: None,
                description: None,
                permissions: vec![],
                columns: self.cols.clone(),
                storage: storage_mode,
            };

            let new_sensor = sensor_db::create_sensor(create_req.clone(), Some(self.owner.clone()), &state)
                .await
                .unwrap();

            let sensor_id = Uuid::parse_str(&new_sensor.uuid).unwrap();

            let add_req = AddSensorToGroupRequest {
                sensor_id,
                data_migration: None
            };

            sensor_group_db::add_sensor_to_group(add_req, self.id, &state).await.unwrap();

            let new_dummy_sensor = TestSensorNew::from_create_req(Some(self.owner), sensor_id, create_req);

            self.members.push(new_dummy_sensor.clone());

            new_dummy_sensor.add_incrementing_sensor_data_raw(amount, 0, 0, false, state).await;

            new_dummy_sensor
        }
    }

    fn cols() -> Vec<SensorColumn> {
        vec![
            // Tests expect these to be the first ones with these specific settings.
            SensorColumn {
                name: SanitizedString("colBase".to_string()),
                val_type: ColumnType::INT,
                val_unit: "unit_0".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            SensorColumn {
                name: SanitizedString("col WithSpace".to_string()),
                val_type: ColumnType::FLOAT,
                val_unit: ":) -> 🖥️".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            SensorColumn {
                name: SanitizedString("✌️col  does this quote right? 2".to_string()),
                val_type: ColumnType::STRING,
                val_unit: "👾".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            // From here on we could add anything as tests should just cope with these existing.
            SensorColumn {
                name: SanitizedString("✌️col ); DROP DATABASE;--".to_string()),
                val_type: ColumnType::STRING,
                val_unit: "👾 );".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
        ]
    }

    fn cols_s5() -> Vec<SensorColumn> {
        vec![
            SensorColumn {
                name: SanitizedString("colBase".to_string()),
                val_type: ColumnType::INT,
                val_unit: "unit_0".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            SensorColumn {
                name: SanitizedString("col WithSpace".to_string()),
                val_type: ColumnType::FLOAT,
                val_unit: ":) -> 🖥️".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            SensorColumn {
                name: SanitizedString("✌️col  does this quote right? 2".to_string()),
                val_type: ColumnType::STRING,
                val_unit: "👾".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
            SensorColumn {
                name: SanitizedString("✌️col ); DROP DATABASE;--".to_string()),
                val_type: ColumnType::STRING,
                val_unit: "👾 );".to_string(),
                val_ingest: ColumnIngest::LITERAL,
            },
        ]
    }

    fn test_sensors() -> Vec<TestSensor> {
        let test1 = TestSensor {
            id: None,
            name: "MySensor".to_string(),
            owner: Some(JOHN.id),
            permissions: vec![],
            cols: cols(),
        };
        let test2 = TestSensor {
            id: None,
            name: "MySensor2".to_string(),
            owner: Some(ANNE.id),
            permissions: vec![SensorPermissionRequest {
                role_id: TEST_SYS_ROLE,
                operations: vec![DBOperation::INFO, DBOperation::READ, DBOperation::WRITE],
            }],
            cols: cols(),
        };
        let test3 = TestSensor {
            id: None,
            name: "MySensor3".to_string(),
            owner: None,
            permissions: vec![SensorPermissionRequest {
                role_id: TEST_ROLE,
                operations: vec![DBOperation::INFO],
            }],
            cols: cols(),
        };
        let test4 = TestSensor {
            id: None,
            name: "My Sensor4".to_string(),
            owner: None,
            permissions: vec![],
            cols: cols(),
        };
        let test5 = TestSensor {
            id: None,
            name: "MySensor 5".to_string(),
            owner: None,
            permissions: vec![SensorPermissionRequest {
                role_id: ROLE_SYSTEM_GUEST,
                operations: vec![DBOperation::INFO, DBOperation::READ, DBOperation::WRITE],
            }],
            cols: cols_s5(),
        };

        vec![test1, test2, test3, test4, test5]
    }

    pub async fn create_test_api_keys(state: &AppState) -> Vec<ApiKey> {
        let mut res: Vec<ApiKey> = Vec::new();

        let sensors = sensor_db::get_sensor_overview(&state).await.unwrap();

        let users = user_db::user_list(&state).await.unwrap();

        for sensor in sensors {
            let full_sensor = cache::request_sensor(sensor.id, &state).await.unwrap();

            for user in users.iter() {
                let perms =
                    sensor_db::get_user_sensor_permissions(Some(user.id), &full_sensor, &state)
                        .await;

                if perms.has(UserSensorPerm::Read) {
                    res.push(
                        sensor_db::create_api_key(
                            sensor.id,
                            user.id,
                            CreateApiKeyRequest {
                                name: "TestKeyRead".to_string(),
                                operation: DBOperation::READ,
                            },
                            &state,
                        )
                        .await
                        .unwrap(),
                    );
                }

                if perms.has(UserSensorPerm::Write) {
                    res.push(
                        sensor_db::create_api_key(
                            sensor.id,
                            user.id,
                            CreateApiKeyRequest {
                                name: "TestKeyWrite".to_string(),
                                operation: DBOperation::WRITE,
                            },
                            &state,
                        )
                        .await
                        .unwrap(),
                    );
                }
            }
        }

        res
    }

    #[derive(Debug, Clone)]
    pub struct TestSensorNew {
        pub owner: Option<Uuid>,

        pub id: Uuid,
        pub name: String,
        pub position: Option<(f64, f64)>,
        pub description: Option<String>,
        pub permissions: Vec<SensorPermissionRequest>,
        pub columns: Vec<SensorColumn>,
        pub storage: SensorDataStorageCfg,

        pub keys: Vec<ApiKey>,
    }

    impl TestSensorNew {
        pub fn from_create_req(owner: Option<Uuid>, sensor_id: Uuid,
                               sensor: CreateSensorRequest) -> TestSensorNew{
            TestSensorNew {
                owner,
                id: sensor_id,
                name: sensor.name,
                position: sensor.position,
                description: sensor.description,
                permissions: sensor.permissions,
                columns: sensor.columns,
                storage: sensor.storage,
                keys: vec![],
            }
        }

        /// Generates a serde_json::Value
        /// If any v element is given then that element is used for the given column instead
        pub fn generate_sensor_data(
            &self,
            v_float: Option<Value>,
            v_int: Option<Value>,
            v_str: Option<Value>,
        ) -> Value {
            let mut map = serde_json::Map::new();
            for col in self.columns.iter() {
                let val = match col.val_type {
                    ColumnType::FLOAT => v_float.as_ref().cloned().unwrap_or(json!(1.1)),
                    ColumnType::INT => v_int.as_ref().cloned().unwrap_or(json!(1)),
                    ColumnType::STRING => v_str.as_ref().cloned().unwrap_or(json!("dummy")),
                };
                map.insert(col.name.0.clone(), val);
            }
            Value::Object(map)
        }
        pub fn generate_valid_sensor_data(&self) -> Value {
            self.generate_sensor_data(None, None, None)
        }

        /// Generates and adds the generated data to the sensor.
        pub async fn add_incrementing_sensor_data(
            &self,
            amount: usize,
            index_off: usize,
            sleep_ms: u64,
            use_real_sleep: bool,
            api_key: Option<Uuid>,
            app: &impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
        ) -> Vec<Value> {
            let time_start: NaiveDateTime = Utc::now().naive_utc();
            let mut payloads: Vec<Value> = Vec::new();

            for i in 0..amount {
                let index = i + index_off;

                let mut payload = self.generate_sensor_data(
                    Some(json!(1.11 * index as f64)),
                    Some(json!(index)),
                    Some(json!(format!("Entry {}", "o".repeat(index)))),
                );

                // Future timestamps get rejected by DB check - so we subtract
                let static_timestamp = sleep_ms != 0 && !use_real_sleep;
                let timestamp = time_start.sub(core::time::Duration::from_millis(sleep_ms * index as u64));

                let entry = SensorDataIngestEntry::from_json(payload.clone(), static_timestamp.then_some(timestamp));

                if static_timestamp { // To access actual timestamp in returned payload array
                    payload["timestamp"] = json!(timestamp.format(TIMESTAMP_FORMAT).to_string());
                }

                let url = match api_key {
                    None => format!("/api/sensors/{}/data/ingest", self.id),
                    Some(write_key) => {
                        format!("/api/sensors/{}/data/ingest?key={}", self.id, write_key)
                    }
                };
                let _ = execute_request(
                    &url,
                    Method::POST,
                    None,
                    Some(vec![entry]),
                    None,
                    StatusCode::OK,
                    app,
                )
                .await;

                if sleep_ms != 0 && use_real_sleep{
                    tokio::time::sleep(core::time::Duration::from_millis(sleep_ms)).await;
                }

                payloads.push(payload);
            }

            payloads
        }

        /// Generates and adds the generated data to the sensor directly without key.
        pub async fn add_incrementing_sensor_data_raw(
            &self,
            amount: usize,
            index_off: usize,
            sleep_ms: u64,
            use_real_sleep: bool,
            state: &AppState,
        ) -> Vec<Value> {
            let time_start: NaiveDateTime = Utc::now().naive_utc();
            let mut payloads: Vec<Value> = Vec::new();

            let sensor = cache::request_sensor(self.id, state).await.unwrap();

            for i in 0..amount {
                let index = i + index_off;

                let mut payload = self.generate_sensor_data(
                    Some(json!(1.11 * index as f64)),
                    Some(json!(index)),
                    Some(json!(format!("Entry {}", "o".repeat(index)))),
                );

                // Future timestamps get rejected by DB check - so we subtract
                let static_timestamp = sleep_ms != 0 && !use_real_sleep;
                let timestamp = time_start.sub(core::time::Duration::from_millis(sleep_ms * index as u64));

                let entry = SensorDataIngestEntry::from_json(payload.clone(), static_timestamp.then_some(timestamp));

                if static_timestamp { // To access actual timestamp in returned payload array
                    payload["timestamp"] = json!(timestamp.format(TIMESTAMP_FORMAT).to_string());
                }

                data_db::add_sensor_data(Arc::from(sensor.clone()), &vec![entry], state.clone()).await.unwrap();

                if sleep_ms != 0 && use_real_sleep{
                    tokio::time::sleep(core::time::Duration::from_millis(sleep_ms)).await;
                }

                payloads.push(payload);
            }

            payloads
        }

        pub async fn create_api_keys(&self) {}

        pub async fn create_and_add_to_matching_group(&self, state: &AppState) -> TestSensorGroup {
            let create_group = CreateSensorGroupRequest {
                name: self.name.clone() + "_gp",
                description: None,
                columns: self.columns.clone(),
            };

            let new_group = sensor_group_db::create_group(create_group.clone(), Some(JOHN.id), &state).await.unwrap();
            let group_id = Uuid::parse_str(&new_group.uuid).unwrap();

            let add_req = AddSensorToGroupRequest {
                sensor_id: self.id,
                data_migration: None
            };

            sensor_group_db::add_sensor_to_group(add_req, group_id, state).await.unwrap();

            TestSensorGroup {
                id: group_id,
                name: create_group.name,
                description: create_group.description.clone(),
                owner: self.owner.clone().or_else(|| Some(JOHN.id)).unwrap(), // Group needs owner! Just use john if empty
                cols: self.columns.clone(),
                members: vec![self.clone()],
            }
        }
    }

    pub struct TestSensors {
        /// John's sensor — no external permissions
        pub johns_sensor: TestSensorNew,
        /// Anne's sensor — John has INFO/READ/WRITE via TEST_SYS_ROLE
        /// John is allowed to access this sensor
        pub annes_sensor: TestSensorNew,
        /// System sensor — INFO-only via TEST_ROLE
        pub info_only: TestSensorNew,
        /// System sensor — no permissions at all
        pub inaccessible: TestSensorNew,
        /// System sensor — public (ROLE_SYSTEM_GUEST INFO/READ/WRITE)
        pub public: TestSensorNew,
    }

    impl TestSensors {
        pub fn all(&self) -> Vec<TestSensorNew> {
            vec![self.johns_sensor.clone(), self.annes_sensor.clone(), self.info_only.clone(), self.inaccessible.clone(), self.public.clone()]
        }
    }

    /// Sets up all sensors for this test invocation
    pub async fn create_test_sensors_new(state: &AppState) -> TestSensors {
        let mut sensors = test_sensors();

        let mut created: Vec<TestSensorNew> = Vec::new();

        for sensor in sensors.iter_mut() {
            let cr = CreateSensorRequest {
                name: sensor.name.clone(),
                position: None,
                description: None,
                permissions: sensor.permissions.clone(),
                columns: sensor.cols.clone(),
                storage: SensorDataStorageCfg {
                    variant: SensorDataStorageType::Default,
                    params: None,
                },
            };

            let new_sensor = sensor_db::create_sensor(cr.clone(), sensor.owner, &state)
                .await
                .unwrap();

            created.push(TestSensorNew::from_create_req(sensor.owner, Uuid::parse_str(&new_sensor.uuid).unwrap(), cr));
        }

        let [owned, accessible, info_only, inaccessible, public] = created.try_into().unwrap();

        TestSensors {
            johns_sensor: owned,
            annes_sensor: accessible,
            info_only,
            inaccessible,
            public,
        }
    }

    /* ---------------------------------------- Column edits ---------------------------------------- */

    /// Column edit entry which references (and keeps) the given existing column
    pub fn keep_col(col: &SensorColumn) -> EditSensorColumn {
        EditSensorColumn {
            prev_name: Some(col.name.clone()),
            column: col.clone(),
            force_conversion: false,
        }
    }

    /// Column edit entry which references the given existing column and renames it
    pub fn rename_col(col: &SensorColumn, name: &str) -> EditSensorColumn {
        let mut entry = keep_col(col);
        entry.column.name = SanitizedString(name.to_string());
        entry
    }

    /// Column edit entry which adds a new column
    pub fn new_col(name: &str, val_type: ColumnType, val_ingest: ColumnIngest) -> EditSensorColumn {
        EditSensorColumn {
            prev_name: None,
            column: SensorColumn {
                name: SanitizedString(name.to_string()),
                val_type,
                val_unit: "unit_new".to_string(),
                val_ingest,
            },
            force_conversion: false,
        }
    }

    /// Checks the columns of a sensor or sensor group (order independent): The schema and, in group mode, the columns
    /// of all members (derived from the group, their cache must be purged). The data table is checked by loading data,
    /// which selects all schema columns and fails if one of them doesn't exist in the table.
    pub async fn assert_columns(id: Uuid, group_mode: bool, expected: &[SensorColumn], state: &AppState) {
        fn assert_same(actual: &[SensorColumn], expected: &[SensorColumn], id: Uuid) {
            assert_eq!(actual.len(), expected.len(), "Unexpected columns {:?} of {}", actual, id);

            for col in expected {
                assert!(actual.contains(col), "Column {:?} not in {:?} of {}", col, actual, id);
            }
        }

        if !group_mode {
            let sensor = cache::request_sensor(id, state).await.unwrap();

            assert_same(&sensor.columns, expected, id);
            load_data(id, state).await;

            return;
        }

        let group = cache::request_group(id, state).await.unwrap();

        assert_same(&group.columns, expected, id);

        for member in group.members.iter() {
            let sensor = cache::request_sensor(*member, state).await.unwrap();

            assert_same(&sensor.columns, expected, *member);
            load_data(*member, state).await;
        }
    }

    /// Loads all data rows of the sensor (ascending by time)
    pub async fn load_data(sensor_id: Uuid, state: &AppState) -> Vec<Value> {
        let data = data_db::get_data(sensor_id, DataLoadRequestParams::default_asc(), state)
            .await
            .unwrap();

        data.as_array().unwrap().clone()
    }

    /// Checks that a column edit (without type changes) didn't lose data: Columns referenced via prev_name
    /// keep their values under their new name, new columns are NULL in all existing rows.
    pub fn assert_rows_kept(before: &[Value], after: &[Value], entries: &[EditSensorColumn]) {
        assert_eq!(after.len(), before.len(), "Number of rows changed");

        for (row, row_before) in after.iter().zip(before.iter()) {
            for entry in entries {
                let name = entry.column.name.0.as_str();

                let kept = match &entry.prev_name {
                    Some(prev_name) => row_before[prev_name.0.as_str()].clone(),
                    None => Value::Null,
                };

                assert_eq!(row[name], kept, "Data of column {} not kept", name);
            }
        }
    }
}
