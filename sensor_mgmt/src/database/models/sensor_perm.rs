use crate::utils::uuid_schema;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

#[allow(non_snake_case)]
#[derive(Debug, Deserialize, sqlx::FromRow, Serialize, Clone, ToSchema)]
pub struct SensorPermission {
    #[schema(schema_with = uuid_schema)]
    pub sensor_id: Uuid,
    #[schema(schema_with = uuid_schema)]
    pub role_id: Uuid,
    pub allow_info: bool,
    pub allow_read: bool,
    pub allow_write: bool,
}
