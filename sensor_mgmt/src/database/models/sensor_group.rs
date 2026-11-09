use crate::database::models::sensor::{to_table_name, SensorColumn};
use crate::utils::uuid_schema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

pub const GROUP_SENSOR_COL_NAME: &str = "sensor_id";

/// Full information about a sensor group returned from the API.
#[derive(Debug, Deserialize, Serialize, Clone, ToSchema)]
pub struct SensorGroupInfo {
    #[schema(schema_with = uuid_schema)]
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    #[schema(schema_with = uuid_schema)]
    pub owner: Option<Uuid>,
    pub columns: Vec<SensorColumn>,
    #[schema(schema_with = uuid_schema)]
    pub members: Vec<Uuid>,
}

#[derive(Debug, Deserialize, Serialize, ToSchema, sqlx::FromRow)]
pub struct ShortGroupInfo {
    #[schema(schema_with = uuid_schema)]
    pub id: Uuid,
    pub name: String,
}

impl SensorGroupInfo {
    pub fn is_owner(&self, user_id: Uuid) -> bool {
        self.owner.is_some() && self.owner.unwrap() == user_id
    }

    pub fn get_table_name(&self) -> String {
        to_table_name(self.id, "g")
    }
}
