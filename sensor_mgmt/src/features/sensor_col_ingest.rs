use crate::database::models::{
    db_structs::SanitizedString,
    sensor::{ColumnIngest, SensorColumn},
};
use anyhow::Result;
use sqlx::PgConnection;

// ------------------------------------------ Initialize -------------------------------------------

/// Sets up the sensor data column ingest modes. Differentiates between single sensor and grouped sensor tables.
pub async fn register_sensor_col_ingest(
    tbl_name: &str,
    col_name: SanitizedString,
    group_mode: bool,
    ingest_mode: ColumnIngest,
    ex: &mut PgConnection,
) -> Result<()> {
    match ingest_mode {
        ColumnIngest::LITERAL => Ok(()),
        ColumnIngest::INCREMENTAL => on_register_incremental(tbl_name, col_name, group_mode, ex).await,
    }
}

// Removes the data column ingest mode (on sensor deletion or before a column edit invalidates it)
pub async fn unregister_sensor_col_ingest(
    tbl_name: &str,
    col: &SensorColumn,
    ex: &mut PgConnection,
) -> Result<()> {
    match col.val_ingest {
        ColumnIngest::LITERAL => Ok(()),
        ColumnIngest::INCREMENTAL => on_remove_incremental(tbl_name, col, ex).await,
    }
}

pub async fn set_sensor_col_ingest_enabled(
    tbl_name: &str,
    col: &SensorColumn,
    enabled: bool,
    ex: &mut PgConnection,
) -> Result<()> {
    match col.val_ingest {
        ColumnIngest::LITERAL => Ok(()),
        ColumnIngest::INCREMENTAL => on_set_incremental_enabled(tbl_name, col, enabled, ex).await,
    }
}

// ------------------------------------------ Incremental ------------------------------------------

async fn on_register_incremental(
    tbl_name: &str,
    col_name: SanitizedString,
    group_mode: bool,
    ex: &mut PgConnection,
) -> Result<()> {
    let res = sqlx::query("select create_sensor_column_ingest_incremental($1, $2, $3)")
        .bind(tbl_name)
        .bind(col_name.0)
        .bind(group_mode)
        .execute(&mut *ex)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = res {
        println!("Failed to initialize IncrementalIngestMode!");
        anyhow::bail!(err)
    }

    Ok(())
}

async fn on_remove_incremental(
    tbl_name: &str,
    col: &SensorColumn,
    ex: &mut PgConnection,
) -> Result<()> {
    let res = sqlx::query("select remove_sensor_column_ingest_incremental($1, $2)")
        .bind(tbl_name)
        .bind(col.name.0.clone())
        .execute(&mut *ex)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = res {
        println!("Failed to remove IncrementalIngestMode!");
        anyhow::bail!(err)
    }

    Ok(())
}

async fn on_set_incremental_enabled(
    tbl_name: &str,
    col: &SensorColumn,
    enabled: bool,
    ex: &mut PgConnection,
) -> Result<()> {
    // Resolve trigger name as created by create_sensor_column_ingest_incremental

    let trigger_res = sqlx::query_scalar::<_, String>("SELECT '_' || hashed_col_name($1, $2, 8) || '_ingest'")
        .bind(tbl_name)
        .bind(col.name.0.as_str())
        .fetch_one(&mut *ex)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    let trigger = match trigger_res {
        Ok(name) => name,
        Err(err) => {
            println!("Failed to resolve IncrementalIngestMode trigger!");
            anyhow::bail!(err)
        }
    };

    let action = if enabled { "ENABLE" } else { "DISABLE" };

    let res = sqlx::query(&format!(r#"ALTER TABLE "{}" {} TRIGGER "{}""#, tbl_name, action, trigger))
        .execute(&mut *ex)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = res {
        println!("Failed to {} IncrementalIngestMode!", action);
        anyhow::bail!(err)
    }

    Ok(())
}

/* ------------------------------------------------ Tests ------------------------------------------------------------ */

#[cfg(test)]
pub mod tests {
    use crate::database::models::db_structs::{DBOperation, SanitizedString};
    use crate::database::models::role::ROLE_SYSTEM_GUEST;
    use crate::database::models::sensor::{ColumnIngest, ColumnType, SensorColumn};
    use crate::database::data_db;
    use crate::features::cache;
    use crate::features::sensor_data_storage::{SensorDataStorageCfg, SensorDataStorageType};
    use crate::handler::models::requests::{CreateSensorRequest, DataLoadRequestParams, SensorDataIngestEntry, SensorPermissionRequest};
    use crate::handler::models::responses::GenericUuidResponse;
    use crate::state::AppState;
    use crate::test::auth::tests::login;
    use crate::test::sensors::tests::TestSensorNew;
    use crate::test::sensors::tests::TestSensors;
    use crate::test::users::tests::JOHN;
    use crate::test::utils::tests::sensor_variant_tests;
    use crate::test::utils::tests::{create_test_app, execute_request};
    use actix_http::{Method, Request, StatusCode};
    use actix_web::body::BoxBody;
    use actix_web::dev::{Service, ServiceResponse};
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use std::sync::Arc;
    use uuid::Uuid;

    sensor_variant_tests!(
        test_literal, test_literal_grouped => body_test_literal,
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    );

    async fn body_test_literal(
        app: impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
        state: AppState,
        test_sens: TestSensors,
    ) {
        let sensor_id = test_sens.public.id;

        // Validate retrieval from db

        let sensor = cache::request_sensor(sensor_id, &state).await.unwrap();

        for elm in sensor.columns.iter() {
            assert_eq!(elm.val_ingest, ColumnIngest::LITERAL);
        }
        test_sens
            .public
            .add_incrementing_sensor_data(10, 0, 0, false, None, &app)
            .await;

        // Check if all data remains the same as ingested (literal)

        let data = data_db::get_data(sensor_id, DataLoadRequestParams::default_asc(), &state)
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
                0 + index as i64
            );
        }
    }

    #[sqlx::test(
        migrations = "../migrations",
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    )]
    async fn test_incremental(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_incremental_body(app, state, false).await;
    }

    #[sqlx::test(
        migrations = "../migrations",
        fixtures("../handler/fixtures/users.sql", "../handler/fixtures/roles.sql")
    )]
    async fn test_incremental_grouped(pool: PgPool) {
        let (app, state) = create_test_app(pool).await;

        test_incremental_body(app, state, true).await;
    }

    async fn test_incremental_body(app: impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
                              state: AppState, grouped: bool) {
        let token = login(&JOHN, &state).await;

        // Create new sensor with incremental column
        let sensor_create_request = CreateSensorRequest {
            name: "MyIncrementalSensor".to_string(),
            description: Some("My new sensor!".to_string()),
            position: Some((50.0, 10.0)),
            permissions: vec![SensorPermissionRequest {
                role_id: ROLE_SYSTEM_GUEST,
                operations: DBOperation::all(),
            }],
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

        let body = execute_request(
            "/api/sensors/create",
            Method::POST,
            None,
            Some(sensor_create_request.clone()),
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;

        let resp: GenericUuidResponse = serde_json::from_value(body).unwrap();

        let specific_test_sensor = TestSensorNew::from_create_req(None, Uuid::parse_str(&resp.uuid).unwrap(), sensor_create_request);

        // If in group mode create respective group for this sensor

        if grouped {
            specific_test_sensor.create_and_add_to_matching_group(&state).await;
        }

        // Validate retrieval from db

        let sensor = cache::request_sensor(specific_test_sensor.id, &state)
            .await
            .unwrap();

        for (index, elm) in sensor.columns.iter().enumerate() {
            if index != 3 {
                assert_eq!(elm.val_ingest, ColumnIngest::INCREMENTAL);
            } else {
                assert_eq!(elm.val_ingest, ColumnIngest::LITERAL);
            }
        }

        // Ingest data into sensor

        let payloads = specific_test_sensor
            .add_incrementing_sensor_data(6, 0, 0, false, None, &app)
            .await;

        // Check if all data is incremented correctly

        let data = data_db::get_data(
            specific_test_sensor.id,
            DataLoadRequestParams::default_asc(),
            &state,
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 6);

        for (index, elm) in elms.iter().enumerate() {
            let mut sum_col1 = 0;
            let mut sum_col2 = 0.0;
            let mut sum_col3 = String::new();

            for i in 0..=index {
                let obj = payloads[i].as_object().unwrap();

                sum_col1 += obj.get("col1").unwrap().as_i64().unwrap();
                sum_col2 += obj.get("col2").unwrap().as_f64().unwrap();
                sum_col3 += obj.get("col3").unwrap().as_str().unwrap();
            }

            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get("col1")
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                sum_col1
            );
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get("col2")
                    .unwrap()
                    .as_f64()
                    .unwrap(),
                sum_col2
            );
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get("col3")
                    .unwrap()
                    .as_str()
                    .unwrap(),
                sum_col3
            );
            assert_eq!(
                elm.as_object()
                    .unwrap()
                    .get("col4")
                    .unwrap()
                    .as_i64()
                    .unwrap(),
                0 + index as i64
            ); // This should stay the same
        }

        // Add null and check if the last value is retained correctly [stay at last val]

        let entry = SensorDataIngestEntry::from_json(
            json!({
                    "col1": null,
                    "col2": null,
                    "col3": null,
                    "col4": 0,
            }),
            None,
        );

        let sensor = Arc::new(
            cache::request_sensor(specific_test_sensor.id, &state)
                .await
                .unwrap(),
        );

        data_db::add_sensor_data(sensor, &vec![entry], state.clone())
            .await
            .unwrap();

        let data = data_db::get_data(
            specific_test_sensor.id,
            DataLoadRequestParams::default_asc(),
            &state.clone(),
        )
        .await
        .unwrap();
        let elms = data.as_array().unwrap();

        assert_eq!(elms.len(), 7);

        assert_eq!(
            elms.last()
                .unwrap()
                .as_object()
                .unwrap()
                .get("col1")
                .unwrap()
                .as_i64()
                .unwrap(),
            elms[elms.len() - 2]
                .as_object()
                .unwrap()
                .get("col1")
                .unwrap()
                .as_i64()
                .unwrap()
        );
        assert_eq!(
            elms.last()
                .unwrap()
                .as_object()
                .unwrap()
                .get("col2")
                .unwrap()
                .as_f64()
                .unwrap(),
            elms[elms.len() - 2]
                .as_object()
                .unwrap()
                .get("col2")
                .unwrap()
                .as_f64()
                .unwrap()
        );
        assert_eq!(
            elms.last()
                .unwrap()
                .as_object()
                .unwrap()
                .get("col3")
                .unwrap()
                .as_str()
                .unwrap(),
            elms[elms.len() - 2]
                .as_object()
                .unwrap()
                .get("col3")
                .unwrap()
                .as_str()
                .unwrap()
        );

        // Remove sensor and check if function gets deleted correctly

        let _ = execute_request(
            &format!("/api/sensors/{}/delete", specific_test_sensor.id),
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
