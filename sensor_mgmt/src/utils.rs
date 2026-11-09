use actix_web::error::JsonPayloadError;
use actix_web::web::{JsonConfig, PathConfig, QueryConfig};
use serde::de::{self, Deserialize, Visitor};
use serde::{self, Deserializer};
use std::fmt;
use utoipa::openapi::{Object, ObjectBuilder};

/* ------------------------------------------------ Utopia Specific ------------------------------------------------------------ */

pub fn uuid_schema() -> Object {
    // Utopia doesn't natively support Uuid ...
    ObjectBuilder::new()
        .schema_type(utoipa::openapi::schema::Type::String)
        .format(Some(utoipa::openapi::SchemaFormat::Custom(
            "uuid".to_string(),
        )))
        .description(Some("A universally unique identifier (UUID)".to_string()))
        .build()
}

/* ------------------------------------------------ Query Params ------------------------------------------------------------ */

pub const QUERY_PARAM_LIST_SEP: &str = ",";

// Trait to define the conversion logic from query parameter string to object
pub trait QueryParam: Sized {
    fn from_query_param(param: String) -> Result<Self, String>;

    fn to_query_param(&self) -> String;
}

pub fn serialize_vec_query_params<T>(list: &Vec<T>) -> String
where
    T: QueryParam,
{
    list.iter()
        .map(|c| c.to_query_param())
        .collect::<Vec<String>>()
        .join(QUERY_PARAM_LIST_SEP)
}

/// Deserializes an optional vec of custom structs separated by "," e.g: cols=A,B,C
pub fn query_param_vec_deserializer<'de, D, T>(deserializer: D) -> Result<Option<Vec<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: QueryParam,
{
    struct StringVecVisitor<T>(std::marker::PhantomData<T>);

    impl<'de, T> Visitor<'de> for StringVecVisitor<T>
    where
        T: QueryParam,
    {
        type Value = Option<Vec<T>>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a string containing a list of objs")
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
        where
            E: de::Error,
        {
            let mut items = Vec::new();

            for param in v.split(QUERY_PARAM_LIST_SEP) {
                items.push(T::from_query_param(param.to_string()).map_err(E::custom)?);
            }

            Ok(Some(items))
        }
    }

    deserializer.deserialize_any(StringVecVisitor(std::marker::PhantomData::<T>))
}

/// Query extractor that behaves like `actix_web::web::Query<T>` but matches
/// query parameter names case-insensitively.
pub struct CIQuery<T>(pub T);

impl<T> CIQuery<T> {
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> std::ops::Deref for CIQuery<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> std::ops::DerefMut for CIQuery<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T: de::DeserializeOwned> actix_web::FromRequest for CIQuery<T> {
    type Error = actix_web::Error;
    type Future = std::future::Ready<Result<Self, Self::Error>>;

    fn from_request(req: &actix_web::HttpRequest, _payload: &mut actix_web::dev::Payload) -> Self::Future {
        let result: Result<Self, actix_web::Error> = serde_urlencoded::from_str::<Vec<(String, String)>>(req.query_string())
            .map_err(|e| AppError::bad_request(format!("Invalid query string: {e}")).into())
            .and_then(|pairs| {
                let lowered: Vec<(String, String)> = pairs
                    .into_iter()
                    .map(|(k, v)| (k.to_lowercase(), v))
                    .collect();
                serde_urlencoded::to_string(&lowered).map_err(|e| {
                    AppError::internal(format!("Query re-encode error: {e}")).into()
                })
            })
            .and_then(|qs| {
                serde_urlencoded::from_str::<T>(&qs)
                    .map_err(|e| AppError::bad_request(format!("Invalid query parameters: {e}")).into())
            })
            .map(CIQuery);

        std::future::ready(result)
    }
}

/// Deserializes any `FromStr` value, relying on the type's own `FromStr` for case handling
pub fn deserialize_from_str<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: std::str::FromStr,
    T::Err: fmt::Display,
{
    let s = String::deserialize(deserializer)?;
    s.parse::<T>().map_err(de::Error::custom)
}

/* ------------------------------------------------ Error handling ------------------------------------------------------------ */

use actix_web::{body::BoxBody, error::ResponseError};
use actix_web::{http::StatusCode, HttpResponse};
use serde::Serialize;

/// An error that can be propagated even back to the endpoint caller
/// Allows adding context information which is NOT shown to the endpoint caller
/// Can wrap a source error

#[derive(Debug)]
pub enum AppError {
    // The generic error type
    // Using HTTP 500 if no status code is set
    InternalError {
        status: Option<StatusCode>,
        msg: Option<String>,
    },

    // HTTP errors

    // 400
    BadRequest {
        msg: Option<String>,
    },

    // 401 - not logged in / invalid credentials
    Unauthorized {
        msg: Option<String>,
    },

    // 403 - logged in (or valid api key) but missing permissions
    Forbidden {
        msg: Option<String>,
    },

    // 404
    NotFound {
        msg: Option<String>,
    },

    // Service specific errors
    // Using HTTP 500
    DatabaseError {
        msg: Option<String>,
    },
    // ExternalServiceError {}
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AppError::InternalError { msg, .. } => write!(
                f,
                "Error {}: {}",
                self.status_code().as_u16(),
                msg.clone().unwrap_or("".to_string()),
            ),
            AppError::BadRequest { msg, .. } => {
                write!(f, "Bad Request: {}", msg.clone().unwrap_or("".to_string()))
            }
            AppError::Unauthorized { msg, .. } => {
                write!(f, "Unauthorized: {}", msg.clone().unwrap_or("".to_string()))
            }
            AppError::Forbidden { msg, .. } => {
                write!(f, "Forbidden: {}", msg.clone().unwrap_or("".to_string()))
            }
            AppError::NotFound { msg, .. } => {
                write!(f, "Not Found: {}", msg.clone().unwrap_or("".to_string()))
            }
            AppError::DatabaseError { msg, .. } => {
                write!(f, "DB Error: {}", msg.clone().unwrap_or("".to_string()))
            }
        }
    }
}

impl std::error::Error for AppError {}

// Note: The '{context:?}' in #[error(...)] uses Debug format for the context Option.
// You might want a custom Display impl if you want more control over how context is shown in logs.
// If implementing Display manually, you'd match self and format the message and context field.

impl AppError {
    //------------- Constructor -----------------
    // All constructors return the error itself, use Err(AppError::...) to return it

    pub fn internal(msg: impl Into<String>) -> Self {
        AppError::InternalError {
            status: Some(StatusCode::INTERNAL_SERVER_ERROR),
            msg: Some(msg.into()),
        }
    }

    pub fn db(msg: impl Into<String>) -> Self {
        AppError::DatabaseError {
            msg: Some(msg.into()),
        }
    }

    pub fn bad_request(msg: impl Into<String>) -> Self {
        AppError::BadRequest {
            msg: Some(msg.into()),
        }
    }

    pub fn unauthorized(msg: impl Into<String>) -> Self {
        AppError::Unauthorized {
            msg: Some(msg.into()),
        }
    }

    pub fn forbidden(msg: impl Into<String>) -> Self {
        AppError::Forbidden {
            msg: Some(msg.into()),
        }
    }

    /// Missing permissions: Forbidden for authenticated users, Unauthorized for guests (a login might help)
    pub fn no_permission(authenticated: bool, msg: impl Into<String>) -> Self {
        match authenticated {
            true => AppError::forbidden(msg),
            false => AppError::unauthorized(msg),
        }
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        AppError::NotFound {
            msg: Some(msg.into()),
        }
    }
}

// Define the structure of the JSON response body - public facing
#[derive(Serialize)]
struct ErrorResponseJson {
    // Consider adding a machine-readable error code or type identifier
    // code: String,
    status: u16,
    message: String, // The message shown to the user
    // Include other public details like validation fields if applicable
    #[serde(skip_serializing_if = "Option::is_none")] // Only include if Some
    fields: Option<Vec<String>>,
}

impl actix_web::error::ResponseError for AppError {
    fn status_code(&self) -> StatusCode {
        // Map each variant to an appropriate HTTP status code
        match self {
            AppError::InternalError { status, .. } => {
                status.unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
            }
            AppError::DatabaseError { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            AppError::BadRequest { .. } => StatusCode::BAD_REQUEST,
            AppError::Unauthorized { .. } => StatusCode::UNAUTHORIZED,
            AppError::Forbidden { .. } => StatusCode::FORBIDDEN,
            AppError::NotFound { .. } => StatusCode::NOT_FOUND,
        }
    }

    fn error_response(&self) -> HttpResponse<BoxBody> {
        let status_code = self.status_code();

        // Central place for logging errors sent to the caller, client errors are expected and only logged as debug
        if status_code.is_server_error() {
            tracing::error!("{}", self);
        } else {
            tracing::debug!("{}", self);
        }

        // Determine the user-facing message
        let (user_message, fields) = match self {
            AppError::BadRequest { msg, .. } => {
                (msg.clone().unwrap_or_else(|| "Bad request".to_string()), None)
            }
            AppError::Unauthorized { msg, .. } => (
                msg.clone()
                    .unwrap_or_else(|| "Unauthorized access".to_string()),
                None,
            ),
            AppError::Forbidden { msg, .. } => {
                (msg.clone().unwrap_or_else(|| "Forbidden".to_string()), None)
            }
            AppError::NotFound { msg, .. } => {
                (msg.clone().unwrap_or_else(|| "Not found".to_string()), None)
            }
            AppError::InternalError { msg, .. } | AppError::DatabaseError { msg, .. } => (
                msg.clone()
                    .unwrap_or_else(|| "Unexpected internal error".to_string()),
                None,
            ),
        };

        // Create the JSON payload struct
        let error_json = ErrorResponseJson {
            status: status_code.as_u16(),
            message: user_message,
            fields, // Include validation fields if present
        };

        // Build the HttpResponse
        HttpResponse::build(status_code).json(error_json)
    }
}

// In your enum definition or an impl block, if not using #[from]
impl From<sqlx::Error> for AppError {
    fn from(err: sqlx::Error) -> Self {
        AppError::DatabaseError {
            msg: Some(err.to_string()), // Or map sqlx error to a message
        }
    }
}
impl From<actix_web::Error> for AppError {
    fn from(value: actix_web::Error) -> Self {
        AppError::InternalError {
            status: None,
            msg: Some(value.to_string()),
        }
    }
}
impl From<rumqttc::ClientError> for AppError {
    fn from(value: rumqttc::ClientError) -> Self {
        AppError::InternalError {
            status: None,
            msg: Some(value.to_string()),
        }
    }
}
impl From<serde_json::Error> for AppError {
    fn from(value: serde_json::Error) -> Self {
        AppError::InternalError {
            status: None,
            msg: Some(value.to_string()),
        }
    }
}
impl From<anyhow::Error> for AppError {
    fn from(value: anyhow::Error) -> Self {
        // Keep the original error if an AppError was wrapped
        value.downcast::<AppError>().unwrap_or_else(|value| AppError::InternalError {
            status: None,
            msg: Some(value.to_string()),
        })
    }
}
impl From<AppError> for HttpResponse {
    fn from(value: AppError) -> Self {
        value.error_response()
    }
}

// Create a JSON extractor config that ensures that requests
pub fn app_json_config() -> JsonConfig {
    JsonConfig::default().error_handler(|err, _req| {
        // Too large bodies are answered by actix (413), like the ingest size limit
        if matches!(err, JsonPayloadError::Overflow { .. } | JsonPayloadError::OverflowKnownLength { .. }) {
            return err.into();
        }
        let response = AppError::bad_request(err.to_string()).error_response();
        actix_web::error::InternalError::from_response(err, response).into()
    })
}

// Path parameters that can't be parsed (e.g. an invalid uuid) are answered with 404 like the actix default,
// but in the AppError format
pub fn app_path_config() -> PathConfig {
    PathConfig::default().error_handler(|err, _req| {
        let response = AppError::not_found(err.to_string()).error_response();
        actix_web::error::InternalError::from_response(err, response).into()
    })
}

// Query parameters that can't be parsed are answered with 400 like the actix default, but in the AppError format
pub fn app_query_config() -> QueryConfig {
    QueryConfig::default().error_handler(|err, _req| {
        let response = AppError::bad_request(err.to_string()).error_response();
        actix_web::error::InternalError::from_response(err, response).into()
    })
}

/* ------------------------------------------------ General ------------------------------------------------------------ */

pub fn generate_random_string(len: usize) -> String {
    let charset = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    (0..len)
        .map(|_| {
            let idx = fastrand::usize(..charset.len());
            charset[idx] as char
        })
        .collect()
}
