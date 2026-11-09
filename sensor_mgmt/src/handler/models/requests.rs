use crate::database::models::data_chain::DataChain;
use crate::database::models::db_structs::{
    DBAggregation, DBOperation, DBOrdering, SanitizedString,
};
use crate::database::models::events::EventHandler;
use crate::database::models::sensor::SensorColumn;
use crate::features::config::TIMESTAMP_FORMAT;
use crate::features::sensor_data_storage::SensorDataStorageCfg;
use crate::utils::uuid_schema;
use crate::utils::{query_param_vec_deserializer, serialize_vec_query_params, QueryParam};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use derive_more::Display;
use utoipa::ToSchema;
use uuid::Uuid;

/// Query Parameters
///
/// The timestamp uses %Y-%m-%dT%H:%M:%S%.3f as the format in the actual db query
#[derive(Serialize, Deserialize, Debug, ToSchema, Clone, Default)]
pub struct DataLoadRequestParams {
    /// The uuid of the key that should be used to verify the authorization to load the data
    /// Leave empty if the data is publicly available
    #[schema(schema_with = uuid_schema)]
    pub key: Option<Uuid>,
    /// How many rows to return
    pub limit: Option<u64>,

    /// How to order the result values, by default no ordering is applied
    pub ordering: Option<DBOrdering>,
    /// Which data column to use for ordering the results, by default time column "created_at" is used
    pub order_col: Option<SanitizedString>,

    // NaiveDateTime is parsed with a trailing "Z" for the TimeZone which cant be parsed by
    // serde_json since NaiveDateTime does not contain a timezone!
    /// ISO 8601 timestamp
    #[schema(example = "2025-02-11T08:27:17")]
    pub from: Option<chrono::NaiveDateTime>,
    /// ISO 8601 timestamp
    #[schema(example = "2025-02-11T08:27:17")]
    pub to: Option<chrono::NaiveDateTime>,

    /// Specifies, how to 'from' interval border should be considered. >= or >
    pub from_inclusive: Option<bool>,

    /// Specifies, how to 'to' interval border should be considered. <= or <
    pub to_inclusive: Option<bool>,

    /// Define, which data columns to retrieve with which preprocessing. Serialized to: cols=col1.min,col2.avg
    /// By default, all data columns are returned (including time column created_at).
    /// If aggregation is defined, the time_grouping value must be specified! [All data cols must provide an aggregation!]
    #[serde(default, deserialize_with = "query_param_vec_deserializer")]
    pub cols: Option<Vec<DataLoadRequestColumn>>,
    /// Define the time interval [s] used for grouping the result values. E.g. 3.600=1hour
    pub time_grouping: Option<u32>,
}

impl DataLoadRequestParams {
    pub fn default_desc() -> Self {
        DataLoadRequestParams::default_with_order(DBOrdering::DESC)
    }

    pub fn default_asc() -> Self {
        DataLoadRequestParams::default_with_order(DBOrdering::ASC)
    }

    /// Default params but with a specific ordering applied
    pub fn default_with_order(ordering: DBOrdering) -> Self {
        Self {
            ordering: Some(ordering),
            ..Default::default()
        }
    }

    /// Method to convert struct fields into a vector when used for query params
    pub fn to_vector(&self) -> Vec<(String, String)> {
        let mut vec = Vec::new();

        if let Some(v) = &self.key {
            vec.push(("key".to_string(), v.to_string()));
        }

        if let Some(v) = &self.limit {
            vec.push(("limit".to_string(), v.to_string()));
        }

        if let Some(v) = &self.ordering {
            vec.push(("ordering".to_string(), v.to_string()));
        }

        if let Some(v) = &self.order_col {
            vec.push(("order_col".to_string(), v.to_string()));
        }

        if let Some(v) = &self.from {
            vec.push(("from".to_string(), v.format(TIMESTAMP_FORMAT).to_string()));
        }

        if let Some(v) = &self.to {
            vec.push(("to".to_string(), v.format(TIMESTAMP_FORMAT).to_string()));
        }

        if let Some(v) = &self.from_inclusive {
            vec.push(("from_inclusive".to_string(), v.to_string()));
        }

        if let Some(v) = &self.to_inclusive {
            vec.push(("to_inclusive".to_string(), v.to_string()));
        }

        if let Some(v) = &self.cols {
            vec.push(("cols".to_string(), serialize_vec_query_params(v)));
        }

        if let Some(v) = &self.time_grouping {
            vec.push(("time_grouping".to_string(), v.to_string()));
        }

        vec
    }
}

#[derive(Serialize, Deserialize, Debug, ToSchema, Clone, Default)]
pub struct DataLoadRequestColumn {
    pub name: SanitizedString,
    pub aggregation: Option<DBAggregation>,
}

impl QueryParam for DataLoadRequestColumn {
    /// Converts from col_name.aggregation into DataLoadRequestColumn object
    fn from_query_param(param: String) -> Result<Self, String> {
        let mut parts = param.splitn(2, '.');
        let name = parts.next().unwrap_or("").to_string();
        let aggregation = match parts.next().filter(|s| !s.is_empty()) {
            Some(s) => Some(
                s.parse::<DBAggregation>()
                    .map_err(|_| format!("Invalid aggregation '{}' for column '{}'", s, name))?,
            ),
            None => None,
        };

        Ok(DataLoadRequestColumn {
            name: SanitizedString(name),
            aggregation,
        })
    }

    /// Converts to col_name.aggregation
    fn to_query_param(&self) -> String {
        // TODO this should be quoted!
        match &self.aggregation {
            Some(agg) => format!("{}.{}", self.name, agg),
            None => format!("{}", self.name),
        }
    }
}

// TODO impl Serialize, Deserialize for DataLoadRequestColumn

#[derive(Serialize, Deserialize, Debug, ToSchema, Clone, Default)]
pub struct DataIngestRequestParams {
    #[schema(schema_with = uuid_schema)]
    pub key: Option<Uuid>,
}

#[derive(Serialize, Deserialize, Debug, ToSchema, Clone)]
pub struct CreateSensorRequest {
    /// varchar(50)
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub permissions: Vec<SensorPermissionRequest>,
    pub columns: Vec<SensorColumn>,
    pub storage: SensorDataStorageCfg,
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct EditSensorRequest {
    /// varchar(50)
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub permissions: Vec<SensorPermissionRequest>,
    /// Absent if the columns should remain unchanged. Must be absent for grouped sensors (their columns can only be changed via the group)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<EditSensorColumn>>,
    pub storage: SensorDataStorageCfg,
}

/// A data column of an edit request. Existing columns are referenced via prev_name and keep their data.
/// Entries without prev_name add new columns (NULL for existing rows). Existing columns which are not
/// referenced by any entry are deleted with their data.
#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct EditSensorColumn {
    /// Name of the existing column this entry replaces. Absent for newly added columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_name: Option<SanitizedString>,
    #[serde(flatten)]
    pub column: SensorColumn,
    /// On a lossy type change (FLOAT->INT, STRING->INT/FLOAT), allow stored values to change instead of rejecting
    /// the edit: FLOAT values are rounded, STRING values normalized (e.g. "007" -> 7), non-convertible values become NULL.
    #[serde(default)]
    pub force_conversion: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct SensorPermissionRequest {
    #[schema(schema_with = uuid_schema)]
    pub role_id: Uuid,
    pub operations: Vec<DBOperation>,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct CreateSensorGroupRequest {
    /// varchar(50)
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub columns: Vec<SensorColumn>,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct EditSensorGroupRequest {
    /// varchar(50)
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Absent if the columns should remain unchanged. Otherwise, the complete new column list
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<Vec<EditSensorColumn>>,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct AddSensorToGroupRequest {
    pub sensor_id: Uuid,
    pub data_migration: Option<AddSensorToGroupDataMigrationMode>,
}

/// Same structure as CreateSensorRequest except the column entry which are derived from the group.
#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct CreateGroupMemberRequest {
    /// varchar(50)
    pub sensor_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<(f64, f64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub permissions: Vec<SensorPermissionRequest>,
    pub storage: SensorDataStorageCfg,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema, Display)]
#[serde(rename_all = "UPPERCASE")]
pub enum AddSensorToGroupDataMigrationMode {
    PURGE = 0, // = Delete all previous data
    MIGRATE = 1, // = Migrate data to new group table (only if schema matches!)
}

#[derive(Serialize, Deserialize, Debug, Clone, ToSchema)]
pub struct SensorDataIngestEntry {
    /// ISO 8601 timestamp
    #[schema(example = "2025-02-11T08:27:17")]
    pub timestamp: Option<chrono::NaiveDateTime>,

    #[serde(flatten)]
    pub data: HashMap<SanitizedString, Value>,
}

impl SensorDataIngestEntry {
    pub fn from_json(col_data: Value, timestamp: Option<chrono::NaiveDateTime>) -> Self {
        let key_vals = col_data.as_object().unwrap();

        let mut col_data = HashMap::new();

        for (key, val) in key_vals.iter() {
            col_data.insert(SanitizedString(key.to_owned()), val.to_owned());
        }

        SensorDataIngestEntry {
            timestamp,
            data: col_data,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, ToSchema, Default)]
pub struct SensorDataDeletionParams {
    #[schema(schema_with = uuid_schema)]
    pub key: Option<Uuid>,

    /// ISO 8601 timestamp
    #[schema(example = "2025-02-11T08:27:17")]
    pub from: Option<chrono::NaiveDateTime>,

    /// ISO 8601 timestamp
    #[schema(example = "2025-02-11T08:27:17")]
    pub to: Option<chrono::NaiveDateTime>,

    /// Specifies, how to 'from' interval border should be considered. >= or >
    pub from_inclusive: Option<bool>,

    /// Specifies, how to 'to' interval border should be considered. <= or <
    pub to_inclusive: Option<bool>,

    /// If true, an empty range interval will perform a full data wipe.
    pub purge: Option<bool>,
}

impl SensorDataDeletionParams {
    /// Method to convert struct fields into a vector when used for query params
    pub fn to_vector(&self) -> Vec<(String, String)> {
        let mut vec = Vec::new();

        if let Some(v) = &self.key {
            vec.push(("key".to_string(), v.to_string()));
        }

        if let Some(v) = &self.from {
            vec.push(("from".to_string(), v.format(TIMESTAMP_FORMAT).to_string()));
        }

        if let Some(v) = &self.to {
            vec.push(("to".to_string(), v.format(TIMESTAMP_FORMAT).to_string()));
        }

        if let Some(v) = &self.from_inclusive {
            vec.push(("from_inclusive".to_string(), v.to_string()));
        }

        if let Some(v) = &self.to_inclusive {
            vec.push(("to_inclusive".to_string(), v.to_string()));
        }

        if let Some(v) = &self.purge {
            vec.push(("purge".to_string(), v.to_string()));
        }

        vec
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterUserRequest {
    pub name: String,
    pub email: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct CreateApiKeyRequest {
    pub name: String,
    pub operation: DBOperation,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct EditUserInfoRequest {
    pub name: String,
    pub email: String,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct CreateRoleRequest {
    pub name: String,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct CreateDataTransformScriptRequest {
    pub name: String,
    pub script: String,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct UpdateDataTransformScriptRequest {
    pub name: String,
    pub script: String,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct CreateEventHandlerRequest {
    pub name: String,
    pub filter: String,
    pub url: String,
    pub method: String,
}

impl CreateEventHandlerRequest {
    pub fn to_new_handler(&self) -> EventHandler {
        EventHandler {
            id: Uuid::new_v4(),
            name: self.name.clone(),
            filter: self.filter.clone(),
            url: self.url.clone(),
            method: self.method.clone(),
        }
    }
}

// Available Protocols for data ingest
#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
pub enum TransportProto {
    HTTP,
    MQTT,
}
impl TransportProto {
    pub fn iterator() -> std::slice::Iter<'static, TransportProto> {
        static PROTOS: [TransportProto; 2] = [TransportProto::HTTP, TransportProto::MQTT];
        PROTOS.iter()
    }
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct UpSertDataTransformScriptRequest {
    pub name: String,
    pub script: String,
}

#[derive(Serialize, Debug, Deserialize, Clone, ToSchema)]
pub struct SetDataChainRequest {
    pub chain: DataChain,
}
