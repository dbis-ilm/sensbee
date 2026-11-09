use log::warn;
use crate::database::models::{db_structs::SanitizedString, sensor_group::ShortGroupInfo, sensor_perm::SensorPermission};
use crate::features::sensor_data_storage::SensorDataStorageType;
use crate::utils::uuid_schema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;

pub const TIME_COL_NAME: &str = "created_at";
pub const TIME_COL_ALIAS: &str = "timestamp";
pub const GROUPED_TIME_COL_NAME: &str = "grouped_time";

/// Function to generate the currently used table_name from an input sensor
pub fn to_table_name(id: uuid::Uuid, prefix: &str) -> String {
    format!("{}_{}", prefix, id.to_string().replace("-", ""))
}

/// Structure for JSON data returned from getting sensor information.
#[derive(Debug, Deserialize, Serialize, Clone, ToSchema)]
pub struct FullSensorInfo {
    #[schema(schema_with = uuid_schema)]
    pub id: uuid::Uuid,
    pub name: String,
    pub position: Option<(f64, f64)>,
    pub description: Option<String>,
    #[schema(schema_with = uuid_schema)]
    pub owner: Option<uuid::Uuid>,
    #[schema(schema_with = uuid_schema)]
    pub group_id: Option<uuid::Uuid>,
    pub columns: Vec<SensorColumn>,
    pub permissions: Vec<SensorPermission>,
    pub storage_type: SensorDataStorageType,
    pub storage_params: Option<Map<String, Value>>,
}

impl FullSensorInfo {
    pub fn is_owner(&self, user_id: uuid::Uuid) -> bool {
        self.owner.is_some() && self.owner.unwrap() == user_id
    }

    /// This function only returns the valid sensor table name if the sensor is not in a group!
    pub fn get_table_name(&self) -> String {
        if self.group_id.is_some() {
            warn!("Sensor {} is in a group, the returned table name does not reflect the actual \
            data table of this sensor! Use the get_table_name of the related sensor group!", self.id);
        }
        
        to_table_name(self.id, "s")
    }
}

#[derive(Debug, Deserialize, Serialize, ToSchema)]
pub struct ShortSensorInfo {
    #[schema(schema_with = uuid_schema)]
    pub id: uuid::Uuid,
    pub name: String,
    // Sensor Position
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    #[schema(schema_with = uuid_schema)]
    pub owner_id: Option<uuid::Uuid>,
    // The group the sensor is a member of, if any
    pub group: Option<ShortGroupInfo>,
}

/// The possible types of values stored in the sensor data table.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Copy, Clone, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
#[schema(
    description = "NOTE: Any INT column will be bound to rust i32. Any FLOAT column will be bound to rust f64. STRING is VARCHAR(50)"
)]
pub enum ColumnType {
    INT = 1,
    FLOAT = 2,
    STRING = 3,
}

/// A helper function for converting int values from the database to ColumnType
impl ColumnType {
    pub fn from_integer(v: i32) -> Self {
        match v {
            1 => Self::INT,
            2 => Self::FLOAT,
            _ => Self::STRING,
        }
    }

    pub fn to_sql_value(&self) -> i32 {
        *self as i32
    }

    pub fn to_sql_type(&self) -> &str {
        match &self {
            ColumnType::INT => "INTEGER",
            ColumnType::FLOAT => "FLOAT",
            _ => "VARCHAR(255)",
        }
    }
}

/// The possible types of ingest data modes for a sensor data column.
/// Literal: Stores the ingested column value directly into the db
/// Incremental: Stores the sum of the last column value and the ingested value into the db
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Copy, Clone, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum ColumnIngest {
    /// Store the provided value directly into the column
    LITERAL = 0,
    /// Increment the last value of the column by the provided new value
    INCREMENTAL = 1,
}

impl ColumnIngest {
    pub fn from_integer(v: i32) -> Self {
        match v {
            0 => Self::LITERAL,
            1 => Self::INCREMENTAL,
            _ => panic!("Unknown value: {}", v),
        }
    }

    pub fn to_sql_value(&self) -> i32 {
        *self as i32
    }
}

/// max length of the name of a sensor column
pub const SENSOR_COL_NAME_MAX: u32 = 50;
/// max length of the val_unit varchar
pub const SENSOR_COL_VAL_UNIT_MAX: u32 = 10;

/// Information about a column in the sensor data table.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, ToSchema)]
pub struct SensorColumn {
    /// varchar(50)
    pub name: SanitizedString, // column name
    pub val_type: ColumnType, // column type
    /// varchar(10)
    pub val_unit: String, // measurement unit
    pub val_ingest: ColumnIngest, // data ingest mode
}