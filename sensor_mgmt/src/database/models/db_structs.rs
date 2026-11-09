use crate::database::models::sensor::ColumnType;
use derive_more::derive::{Display, FromStr};
use serde::Deserializer;
use serde_derive::Serialize;
use sqlx::postgres::{PgTypeInfo, PgValueRef};
use sqlx::{Decode, Type};
use utoipa::ToSchema;
use crate::utils::deserialize_from_str;

/// Modes for database operations - used for access control to sensor measurements.
#[derive(Debug, Clone, Serialize, ToSchema, Hash, Eq, PartialEq, FromStr)]
#[serde(rename_all = "UPPERCASE")]
pub enum DBOperation {
    INFO = 0,  // obtain information about sensor
    READ = 1,  // read measurement data
    WRITE = 2, // write measurement data
}

impl<'de> serde::Deserialize<'de> for DBOperation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_from_str(deserializer) // Case-insensitive enum parsing
    }
}

impl<'r> Decode<'r, sqlx::Postgres> for DBOperation {
    fn decode(value: PgValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        let s: &str = <&str as Decode<sqlx::Postgres>>::decode(value)?;
        Ok(s.parse::<DBOperation>()?)
    }
}

impl Type<sqlx::Postgres> for DBOperation {
    fn type_info() -> PgTypeInfo {
        <&str as Type<sqlx::Postgres>>::type_info()
    }

    fn compatible(ty: &PgTypeInfo) -> bool {
        // Allow anything compatible with &str (TEXT, VARCHAR, etc.)
        <&str as Type<sqlx::Postgres>>::compatible(ty)
    }
}

impl DBOperation {
    pub fn as_str(&self) -> &'static str {
        match self {
            DBOperation::INFO => "INFO",
            DBOperation::READ => "READ",
            DBOperation::WRITE => "WRITE",
        }
    }

    pub fn all() -> Vec<DBOperation> {
        vec![DBOperation::INFO, DBOperation::READ, DBOperation::WRITE]
    }
}

#[derive(Debug, Clone, Serialize, ToSchema, Display, FromStr)]
#[serde(rename_all = "UPPERCASE")]
pub enum DBOrdering {
    DEFAULT = 0,
    ASC = 1,
    DESC = 2,
}

impl<'de> serde::Deserialize<'de> for DBOrdering {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_from_str(deserializer) // Case-insensitive enum parsing
    }
}

#[derive(Debug, Clone, Serialize, ToSchema, Display, FromStr)]
#[serde(rename_all = "UPPERCASE")]
pub enum DBAggregation {
    MIN = 0,
    MAX = 1,
    SUM = 2,
    AVG = 3,
    COUNT = 4,
}

impl<'de> serde::Deserialize<'de> for DBAggregation {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserialize_from_str(deserializer) // Case-insensitive enum parsing
    }
}

impl DBAggregation {
    pub fn as_str(&self) -> &'static str {
        match self {
            DBAggregation::MIN => "MIN",
            DBAggregation::MAX => "MAX",
            DBAggregation::SUM => "SUM",
            DBAggregation::AVG => "AVG",
            DBAggregation::COUNT => "COUNT",
        }
    }

    pub fn get_result_type(&self, in_type: ColumnType) -> Option<ColumnType> {
        match self {
            DBAggregation::MIN => Some(in_type),
            DBAggregation::MAX => Some(in_type),
            DBAggregation::SUM => {
                // Only valid for numeric types
                if in_type == ColumnType::INT || in_type == ColumnType::FLOAT {
                    return Some(in_type);
                }

                None
            }
            DBAggregation::AVG => {
                // Only valid for numeric types
                if in_type == ColumnType::INT || in_type == ColumnType::FLOAT {
                    return Some(ColumnType::FLOAT);
                }

                None
            }
            DBAggregation::COUNT => Some(ColumnType::INT),
        }
    }

    pub fn as_db_op(&self) -> &str {
        self.as_str()
    }
}

/// A string that rejects " within itself.
/// Must be used when the value will be injected into SQL queries as an identifier.
#[derive(Debug, Clone, Serialize, ToSchema, Display, Default, Hash, Eq, PartialEq)]
pub struct SanitizedString(pub String);

impl<'de> serde::Deserialize<'de> for SanitizedString {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        if s.contains('"') {
            return Err(serde::de::Error::custom(
                "field contains illegal character '\"'",
            ));
        }
        Ok(SanitizedString(s))
    }
}
