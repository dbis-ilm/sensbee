use crate::database::models::db_structs::DBOrdering;
use crate::database::models::db_structs::SanitizedString;
use crate::database::models::sensor::{ColumnType, FullSensorInfo, SensorColumn, GROUPED_TIME_COL_NAME, TIME_COL_NAME};
use crate::features::cache;
use crate::features::config::TIMESTAMP_FORMAT;
use crate::handler::models::requests::{
    DataLoadRequestParams, SensorDataDeletionParams, SensorDataIngestEntry,
};
use crate::state::AppState;
use crate::utils::AppError;
use serde_json::{Map, Value};
use sqlx::postgres::PgArguments;
use sqlx::query::Query;
use sqlx::{Execute, Postgres, QueryBuilder, Row};
use std::sync::Arc;
use crate::database::models::sensor_group::GROUP_SENSOR_COL_NAME;
/* -------------------------------------------- Delete --------------------------------------------- */

/// Deletes entries from the sensor data table in the specified time range. Also works for sensors
/// that are grouped. In this case, data is deleted from the shared group table.
pub async fn delete_sensor_data(
    sensor_id: uuid::Uuid,
    data: SensorDataDeletionParams,
    state: &AppState,
) -> anyhow::Result<()> {
    let sensor = cache::request_sensor(sensor_id, &state)
        .await
        .ok_or_else(|| AppError::not_found(format!("No sensor with id {}!", sensor_id)))?;

    let table_name = get_sensor_data_table_name(&sensor, state).await?;

    let mut query_builder: QueryBuilder<Postgres> =
        QueryBuilder::new(format!("DELETE FROM \"{}\"", table_name));

    query_builder.push(create_filter_predicate(
        sensor.group_id.map(|_| sensor.id),
        data.from,
        data.to,
        data.from_inclusive.unwrap_or(true),
        data.to_inclusive.unwrap_or(true),
    ));

    let query = query_builder.build();

    let query_result = query
        .execute(&state.db)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if query_result.is_err() {
        log::error!("{:?}", query_result.unwrap_err());
        anyhow::bail!("Couldn't delete sensor data in specified range!");
    }

    Ok(())
}

/* ------------------------------------------- Retrieve -------------------------------------------- */

/// Fetches data specified by the given predicates in SensorDataRequest. Automatically chooses the
/// correct data table depending on if the sensor is in a group or not.
pub async fn get_data(
    sensor_id: uuid::Uuid,
    request: DataLoadRequestParams,
    state: &AppState,
) -> anyhow::Result<Value> {
    let sensor = cache::request_sensor(sensor_id, &state)
        .await
        .ok_or_else(|| AppError::not_found(format!("No sensor with id {}!", sensor_id)))?;

    // --- Create Select Section ---

    let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new("SELECT ");
    let mut query_builder_separated = query_builder.separated(", ");

    let mut vec_erequested_cols: Vec<SensorColumn> = Vec::new();

    match &request.cols {
        Some(cols) => {
            // Only consider specified data columns / time column

            let mut agg_cols = 0;
            let mut non_agg_cols = 0;

            for col in cols.iter() {
                if col.name.0 == TIME_COL_NAME {
                    // Skip for now, added later
                    continue;
                }

                let sensor_col = sensor.columns.iter().find(|c| c.name == col.name);

                if sensor_col.is_none() {
                    return Err(AppError::bad_request(format!("Data column {} does not exist!", col.name)).into());
                }

                match &col.aggregation {
                    Some(aggregation) => {
                        let mut res_sens_col = sensor_col.unwrap().clone();
                        let target_type = aggregation.get_result_type(res_sens_col.val_type);

                        if target_type.is_none() {
                            return Err(AppError::bad_request(format!(
                                "Aggregation {} on column {} with type {:?} not allowed",
                                aggregation,
                                col.name,
                                res_sens_col.val_type
                            ))
                            .into());
                        }

                        res_sens_col.val_type = target_type.unwrap();

                        // Ensure correct type handling since aggregations return huge data types
                        let type_cast = format!("::{}", res_sens_col.val_type.to_sql_type());

                        agg_cols += 1;
                        query_builder_separated.push(format!(
                            "{}(\"{}\"){} as \"{}\"",
                            aggregation.as_db_op(),
                            col.name,
                            type_cast,
                            col.name
                        ));

                        vec_erequested_cols.push(res_sens_col);
                    }
                    None => {
                        non_agg_cols += 1;
                        query_builder_separated.push(format!("\"{}\"", col.name));
                        vec_erequested_cols.push(sensor_col.unwrap().clone());
                    }
                };
            }

            if agg_cols > 0 && request.time_grouping.is_none() {
                return Err(AppError::bad_request("Time grouping is missing for aggregated data retrieval!").into());
            }

            if request.time_grouping.is_some() && agg_cols == 0 {
                return Err(AppError::bad_request(
                    "Time grouping was specified but no aggregated data columns where provided!",
                )
                .into());
            }

            if agg_cols > 0 && non_agg_cols > 0 {
                return Err(AppError::bad_request(
                    "Can't combine aggregated data columns with non aggregated data columns!",
                )
                .into());
            }

            if let Some(time_grouping) = &request.time_grouping {
                // Modulo-like operation to create time buckets based on grouping interval
                query_builder_separated.push(format!(
                    "to_timestamp(floor(extract(epoch FROM \"{}\") / {}) * {})::timestamp AS \"{}\"",
                    TIME_COL_NAME, time_grouping, time_grouping, GROUPED_TIME_COL_NAME
                ));
            } else {
                query_builder_separated.push(format!("\"{}\"", TIME_COL_NAME));
            }
        }
        None => {
            if request.time_grouping.is_some() {
                return Err(AppError::bad_request(
                    "Time grouping was specified but no aggregated data columns where provided!",
                )
                .into());
            }

            // Default, include all data columns + time column
            query_builder_separated.push(format!("\"{}\"", TIME_COL_NAME));

            for column in sensor.columns.as_slice() {
                query_builder_separated.push(format!("\"{}\"", column.name.clone()));

                vec_erequested_cols.push(column.to_owned());
            }
        }
    }

    if vec_erequested_cols.len() == 0 {
        return Err(AppError::bad_request("No data columns specified to retrieve!").into());
    }

    // --- Create From Section ---

    let table_name = get_sensor_data_table_name(&sensor, state).await?;

    query_builder.push(format!(" FROM \"{}\"", table_name));

    // --- Handle predicates based on the request ---

    query_builder.push(create_filter_predicate(
        sensor.group_id.map(|_| sensor.id),
        request.from,
        request.to,
        request.from_inclusive.unwrap_or(true),
        request.to_inclusive.unwrap_or(true),
    ));

    // --- Handle grouping ---

    if request.time_grouping.is_some() {
        query_builder.push(format!(" GROUP BY \"{}\"", GROUPED_TIME_COL_NAME));
    }

    // --- Handle ordering and limit ---
    // If ordering is not set, we enforce it to a deterministic DESC ordering

    {
        let mut order_col = request
            .order_col
            .unwrap_or(SanitizedString(TIME_COL_NAME.to_string()));

        // For aggregated queries with use the aggregated time col
        if request.time_grouping.is_some()
            && order_col == SanitizedString(TIME_COL_NAME.to_string())
        {
            order_col = SanitizedString(GROUPED_TIME_COL_NAME.to_string());
        }

        match request.ordering.unwrap_or(DBOrdering::DESC) {
            DBOrdering::ASC => query_builder.push(format!(" ORDER BY \"{}\" ASC", order_col)),
            DBOrdering::DESC => query_builder.push(format!(" ORDER BY \"{}\" DESC", order_col)),
            DBOrdering::DEFAULT => query_builder.push(""),
        };
    }

    if request.limit.is_some() {
        query_builder.push(format!(" LIMIT {}", request.limit.unwrap()));
    }

    // --- Build and execute query ---

    let query = build_uncached_query(&mut query_builder);

    let sql = query.sql();
    log::debug!("query: {}", sql);

    let query_result = query
        .fetch_all(&state.db)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if query_result.is_err() {
        println!("{:?}", query_result.unwrap_err());
        anyhow::bail!("Couldn't fetch sensor data with the specified predicates!");
    }

    // --- Parse result ---

    let query_result = query_result.unwrap();

    let mut array = Vec::<Value>::new();
    for row in query_result {
        let mut map = Map::new();

        if let Ok(created_at) = row.try_get::<chrono::NaiveDateTime, _>(TIME_COL_NAME) {
            map.insert(
                TIME_COL_NAME.to_string(),
                serde_json::json!(created_at.format(TIMESTAMP_FORMAT).to_string()),
            );
        }

        if let Ok(interval) = row.try_get::<chrono::NaiveDateTime, _>(GROUPED_TIME_COL_NAME) {
            map.insert(
                GROUPED_TIME_COL_NAME.to_string(),
                serde_json::json!(interval.format(TIMESTAMP_FORMAT).to_string()),
            );
        }

        // Extracts values for each requested column, inserting None if columns contains NULL or value is not parsable

        for col in vec_erequested_cols.as_slice() {
            let col_name = col.name.clone();

            match &col.val_type {
                ColumnType::INT => match row.try_get::<Option<i32>, _>(col_name.0.as_str()) {
                    Ok(val) => {
                        map.insert(col_name.0.clone(), serde_json::json!(val));
                    }
                    Err(err) => {
                        eprintln!(
                            "Failed to retrieve INT value for column '{}'. Error: '{}'",
                            col_name, err
                        );
                    }
                },

                ColumnType::FLOAT => match row.try_get::<Option<f64>, _>(col_name.0.as_str()) {
                    Ok(val) => {
                        map.insert(col_name.0.clone(), serde_json::json!(val));
                    }
                    Err(err) => {
                        eprintln!(
                            "Failed to retrieve INT value for column '{}'. Error: '{}'",
                            col_name, err
                        );
                    }
                },

                ColumnType::STRING => match row.try_get::<Option<String>, _>(col_name.0.as_str()) {
                    Ok(val) => {
                        map.insert(col_name.0.clone(), serde_json::json!(val));
                    }
                    Err(err) => {
                        eprintln!(
                            "Failed to retrieve INT value for column '{}'. Error: '{}'",
                            col_name, err
                        );
                    }
                },
            }
        }

        array.push(serde_json::json!(map));
    }

    Ok(serde_json::json!(array))
}

/// Returns the correct table name storing the sensor data.
/// For single sensor -> separate sensor table, For grouped sensors -> Shared group table
async fn get_sensor_data_table_name(sensor: &FullSensorInfo, state: &AppState) -> anyhow::Result<String>{
    if let Some(group_id) = sensor.group_id {
        Ok(cache::request_group(group_id, state)
            .await
            .ok_or_else(|| anyhow::anyhow!("No group {} for sensor {} found!", group_id, sensor.id))?
            .get_table_name())
    } else {
        Ok(sensor.get_table_name())
    }
}

/// Builds a query on a sensor data table, which is not cached as prepared statement:
/// A data column change keeps the SQL identical, so cached statements would fail with
/// "cached plan must not change result type" or bind values with outdated parameter types.
/// Cached statements would rarely be reused anyway, since the SQL of data queries is highly dynamic
/// (requested columns, filters, limit, number of entries, timestamps).
fn build_uncached_query<'q, 'args>(query_builder: &'q mut QueryBuilder<'args, Postgres>) -> Query<'q, Postgres, PgArguments> {
    query_builder.build().persistent(false)
}

fn create_filter_predicate(
    grouped_sensor_id: Option<uuid::Uuid>, // If sensor is in a shared group table, we need sensor identifier
    from: Option<chrono::NaiveDateTime>,
    to: Option<chrono::NaiveDateTime>,
    from_inclusive: bool,
    to_inclusive: bool,
) -> String {
    // Collect predicates

    let mut predicates: Vec<String> = Vec::new();

    if grouped_sensor_id.is_some() {
        predicates.push(format!("{} = '{}'", GROUP_SENSOR_COL_NAME, grouped_sensor_id.unwrap()));
    }

    if from.is_some() {
        predicates.push(format!(
            "{} {} {}",
            TIME_COL_NAME,
            if from_inclusive { ">=" } else { ">" },
            from.unwrap()
                .format(&format!("'{}'", TIMESTAMP_FORMAT).to_string())
        ));
    }

    if to.is_some() {
        predicates.push(format!(
            "{} {} {}",
            TIME_COL_NAME,
            if to_inclusive { "<=" } else { "<" },
            to.unwrap()
                .format(&format!("'{}'", TIMESTAMP_FORMAT).to_string())
        ));
    }

    // Build query string

    let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new("");

    if !predicates.is_empty() {
        query_builder.push(" WHERE ");

        for (idx, predicate) in predicates.iter().enumerate() {
            if idx != 0 {
                query_builder.push(" AND ");
            }

            query_builder.push(predicate);
        }
    }

    query_builder.into_sql()
}

/* -------------------------------------------- Ingest --------------------------------------------- */

/// Add sensor measurement data given as JSON data to the sensor data table. If sensor is grouped,
/// the data is added to the shared group table instead.
/// If any of the entries to insert does not contain any valid values, the whole request will be rejected.
pub async fn add_sensor_data(
    sensor: Arc<FullSensorInfo>,
    data: &Vec<SensorDataIngestEntry>,
    state: AppState,
) -> anyhow::Result<()> {
    let table_name = get_sensor_data_table_name(&sensor, &state).await?;

    let mut query_builder: QueryBuilder<Postgres> =
        QueryBuilder::new(format!("INSERT INTO \"{}\" (", table_name));

    // Push all columns of the sensor to query
    let mut cols_sep = query_builder.separated(", ");

    for col in sensor.columns.iter() {
        cols_sep.push(format!("\"{}\"", &col.name));
    }

    // If in group mode, use sensor identifier as additional column

    if sensor.group_id.is_some() {
        cols_sep.push(GROUP_SENSOR_COL_NAME);
    }

    // If data provides explicit timestamp, otherwise auto-generated by the db

    cols_sep.push(TIME_COL_NAME.to_string());

    cols_sep.push_unseparated(") VALUES");

    // Collect data to insert into sensor table

    for (idx, entry) in data.iter().enumerate() {
        let mut vals_sep = query_builder.separated(", ");

        if idx > 0 {
            vals_sep.push_unseparated(",");
        }

        // Only insert data for valid cols into the sensor, otherwise NULL

        let mut valid_cols = 0;

        vals_sep.push_unseparated(" (");

        // Insert column data values

        for col in sensor.columns.iter() {
            let prov_col_val = &entry.data.get(&col.name);

            if prov_col_val.is_some() {
                valid_cols += 1;

                // Column is valid, parse provided value or NULl if invalid
                match &col.val_type {
                    ColumnType::INT => {
                        vals_sep.push_bind(prov_col_val.unwrap().as_i64());
                    }
                    ColumnType::FLOAT => {
                        vals_sep.push_bind(prov_col_val.unwrap().as_f64());
                    }
                    ColumnType::STRING => {
                        vals_sep.push_bind(prov_col_val.unwrap().as_str());
                    }
                }
            } else {
                match &col.val_type {
                    ColumnType::INT => {
                        vals_sep.push_bind(None::<i64>);
                    }
                    ColumnType::FLOAT => {
                        vals_sep.push_bind(None::<f64>);
                    }
                    ColumnType::STRING => {
                        vals_sep.push_bind(None::<String>);
                    }
                }
            }
        }

        // Insert sensor identifier if in group mode

        if sensor.group_id.is_some() { // Grouped -> use sensor identifier
            vals_sep.push_bind(sensor.id);
        }

        // Insert created_at timestamp if provided in data - otherwise DEFAULT

        vals_sep.push(
            entry
                .timestamp
                .map(|ts| format!("'{}'", ts.format(TIMESTAMP_FORMAT)))
                .unwrap_or_else(|| "DEFAULT".to_string()),
        );

        vals_sep.push_unseparated(")");

        if valid_cols == 0 {
            return Err(AppError::bad_request(format!(
                "No valid columns to insert data into the sensor {}!",
                sensor.id
            ))
            .into());
        }
    }

    // Execute query

    let query = build_uncached_query(&mut query_builder);

    let mut tx = state.db.begin().await?;

    let res = query
        .execute(&mut *tx)
        .await
        .map_err(|err: sqlx::Error| err.to_string());

    if let Err(err) = res {
        anyhow::bail!(err)
    }

    tx.commit().await?;

    Ok(())
}
