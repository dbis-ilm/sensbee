#[cfg(test)]
pub mod tests {
    use crate::authentication::{token, token_cache};
    use crate::handler::main_hdl::{config, route_not_found};
    use crate::state::{init_app_state, AppState};
    use crate::test::auth::tests::{login, logout};
    use crate::test::users::tests::JANE;
    use crate::utils::{app_json_config, app_path_config, app_query_config};
    use actix_http::body::BoxBody;
    use actix_http::{header, Method, Request};
    use actix_web::dev::{Service, ServiceResponse};
    use actix_web::http::header::{Accept, ContentType};
    use actix_web::http::StatusCode;
    use actix_web::test::TestRequest;
    use actix_web::{test, web, App};
    use serde::Serialize;
    use serde_json::{json, Value};
    use sqlx::PgPool;
    use uuid::Uuid;

    pub async fn create_test_app(
        pool: PgPool,
    ) -> (
        impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
        AppState,
    ) {
        let state = init_app_state(pool);

        let app = App::new()
            .app_data(app_json_config())
            .app_data(app_path_config())
            .app_data(app_query_config())
            .app_data(web::Data::new(state.clone()))
            .configure(config)
            .default_service(web::to(route_not_found));

        let app = test::init_service(app).await;

        (app, state)
    }

    /// Generates a pair of `#[sqlx::test]` entry points from one shared test body to execute
    /// sensor-specific tests first for the regular test sensors and second for all test sensors
    /// in grouped mode (grouped into their own group with various dummy sensors/data added to it).
    macro_rules! sensor_variant_tests {
        (
            $single:ident, $grouped:ident => $body:path,
            fixtures($($fixture:literal),+ $(,)?)
        ) => {
            #[sqlx::test(migrations = "../migrations", fixtures($($fixture),+))]
            async fn $single(pool: PgPool) {
                let (app, state) = create_test_app(pool).await;
                let test_sens = crate::test::sensors::tests::create_test_sensors_new(&state).await;
                $body(app, state, test_sens).await;
            }

            #[sqlx::test(migrations = "../migrations", fixtures($($fixture),+))]
            async fn $grouped(pool: PgPool) {
                let (app, state) = create_test_app(pool).await;
                let test_sens = crate::test::sensors::tests::create_test_sensors_new(&state).await;

                for sensor in test_sens.all() {
                    let mut group = sensor.create_and_add_to_matching_group(&state).await;

                    // Add various other sensors to the group with different storage modes and data
                    // to test correct predicate handling of group-related sensor/data operations.

                    let default_sm = crate::features::sensor_data_storage::SensorDataStorageCfg {
                        variant: crate::features::sensor_data_storage::SensorDataStorageType::Default,
                        params: None,
                    };

                    group.add_dummy_sensor_with_data(10, default_sm, &state).await;

                    let buffer_sm = crate::features::sensor_data_storage::SensorDataStorageCfg {
                        variant: crate::features::sensor_data_storage::SensorDataStorageType::RingBufferCount,
                        params: serde_json::json!({"count": 10}).as_object().cloned(),
                    };

                    group.add_dummy_sensor_with_data(20, buffer_sm, &state).await;

                    let buffer_sm = crate::features::sensor_data_storage::SensorDataStorageCfg {
                        variant: crate::features::sensor_data_storage::SensorDataStorageType::RingBufferInterval,
                        params: serde_json::json!({"interval": 10}).as_object().cloned(),
                    };

                    group.add_dummy_sensor_with_data(20, buffer_sm, &state).await;
                }

                $body(app, state, test_sens).await;
            }
        };
    }
    pub(crate) use sensor_variant_tests;

    pub async fn execute_request<T>(
        api_path: &str,
        method: Method,
        params: Option<Vec<(String, String)>>,
        payload: Option<T>,
        token: Option<String>,
        expected_status: StatusCode,
        app: impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
    ) -> Value
    where
        T: Serialize + Clone,
    {
        let create_request = || -> TestRequest {
            match method {
                Method::GET => TestRequest::get(),
                Method::POST => TestRequest::post(),
                Method::PUT => TestRequest::put(),
                Method::DELETE => TestRequest::delete(),
                Method::PATCH => TestRequest::patch(),
                _ => unreachable!(),
            }
        };

        // NOTE this could be a parameter if needed later on
        let expected_content_type = ContentType::json();

        let mut req = create_request().uri(api_path);

        // If we have query params present, parse them and add them to the uri
        if let Some(param_vec) = params {
            let new_api_path = format!(
                "{}?{}",
                api_path,
                serde_urlencoded::to_string(param_vec).unwrap()
            );
            req = create_request().uri(new_api_path.as_str());
        }

        let mut body = json!("");
        match payload {
            None => {}
            Some(v) => {
                req = req.set_json(v.clone());
                body = json!(v);
            }
        }

        match token {
            None => {}
            Some(token) => {
                req = req.insert_header((header::AUTHORIZATION, token));
            }
        };

        // Tell the server that we want to always receive a JSON response
        req = req.append_header(Accept::json());
        let resp: ServiceResponse = test::call_service(&app, req.to_request()).await;
        let resp_status_code = resp.status();

        // Check the content type header
        let mut is_expected_content_type = false;
        let ct_header = resp.headers().get(header::CONTENT_TYPE);
        let mut ct_header_str: String = "".to_string();
        match ct_header {
            None => {}
            Some(ct) => {
                is_expected_content_type =
                    ct.to_str().unwrap() == expected_content_type.to_string().as_str();
                ct_header_str = ct.to_str().unwrap().to_owned();
            }
        }

        let body_bytes = test::read_body(resp).await;
        if body_bytes.len() == 0 && resp_status_code == expected_status {
            return json!({});
        }
        let result = serde_json::from_slice(&body_bytes);
        let parsed_result = match result {
            Err(err) => {
                println!("=== REQUEST");
                println!("HTTP:  {} {}", method, api_path);
                println!("Body: {:?}", body);
                println!("=== RESPONSE");
                println!(
                    "Status:    (is) {} ? {} (should be)",
                    resp_status_code, expected_status
                );
                println!(
                    "ContentType:   (is) {} ? {} (should be) => {}",
                    ct_header_str, expected_content_type, is_expected_content_type
                );
                println!("Response body:    '{:?}'", body_bytes.clone());
                panic!("Failed to deserialize as JSON body: {:?}", err);
            }
            Ok(d) => d,
        };

        // Assertion
        if resp_status_code != expected_status || !is_expected_content_type {
            println!("=== REQUEST");
            println!("HTTP:  {} {}", method, api_path);
            println!("Body: {:?}", body);
            println!("=== RESPONSE");
            println!(
                "Status:    (is) {} ? {} (should be)",
                resp_status_code, expected_status
            );
            println!(
                "ContentType:   (is) {} ? {} (should be) => {}",
                ct_header_str, expected_content_type, is_expected_content_type
            );
            println!("{}", parsed_result);
            panic!("Either status or contentType are unexpected!");
        }

        parsed_result
    }

    pub async fn test_invalid_auth<T: Serialize + Clone>(
        api_path: &str,
        method: Method,
        payload: Option<T>,
        state: &AppState,
        app: impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
    ) where
        T: Serialize + Clone,
    {
        // --- Perform API call without token - Should fail ---

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            None,
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // --- Perform API call with invalid token - Should fail ---

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some("invalid_token".to_string()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // --- Perform API call with expired token - Should fail ---

        let token_details =
            token::generate_jwt_token(JANE.id, -100, &state.jwt.private_key).unwrap();

        token_cache::register_token(token_details.token_uuid, token_details.clone()); // Register to be able to remove it during request

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some(token_details.token.unwrap()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // Check if expired token was removed

        assert!(!token_cache::has_token(token_details.token_uuid).0);

        // --- Perform API call with token created by invalid secret - Should fail ---

        let token_details = token::generate_jwt_token(
            JANE.id,
            state.jwt.max_age,
            &"-----BEGIN PRIVATE KEY-----
MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQDvTZ0LKRtxaleC
xpU+QpN9iYQwPJtl0FNhTVZnYjMlDZscqsv+xi62Hr5CiQHpvAkNfVJ/yZ/TeN1J
IUiMNB7oQimvysCdvalm1gGtZZnQ1T0SlmYYpHXodbA/T5zITkdfdhvQeFsVmhvp
B0PsXol5IZmSFecK737ulX2bRjCZmFa2WbEM1aV+0vchYBCSIgLHEWySN3mG8JQ3
dqZIyIlPaGBTeBUVjBTzIhBg4XHJKPuyTwcGMlZQBE1ORO4uHCMKD9PRIU8oY/MH
5VX2PaszRkQZ4AU0+f26R7k3gfg9c8Cs1r3F0hNVFjWGCHF3e7CSoOe5/rzgEQF0
+yuUz39pAgMBAAECggEAC5VN6/egKq/7Tur2V+ZolbvFkIEqg3XfR1czPrtX3uwG
7U8OI0WsBqg7zOQtWcc+h+7gQqu7hwSzb2IDTTgLo/Hp6yatBqWi0MW8nIxNsvhT
ZbYueHRjea5SqunbXK2/Ui1ZINDmlcfZIIE3xjX4QQsBkDrrrVGU6w8E3rJ50UFg
wIbiRdBYNWulJlNjS0QchNRSFz3+6eILTFJAKO4dK7SqWsZBHZjLhjORFDUlzKDD
5+mDAOCs8P6J/7vd4OxCPNiXRkNxRsh1gvjZO3KQJ3AMYYOe9ohFmNYNew+pkTwu
fRoVhZc7XmG81SaJit3mwR6Kv4eAcz0fIp9iVnXU1QKBgQD6p0OOGHL+8SUS2ABb
S0nOA44OwMafQ3ahPq7ZxmuR/Ws2bkYa1KZO7yRr+2U8zLstjf3frenOkykC40vq
2opKY+j9mhGx4Ys0TlYClTjOlwkCx2qCTSxcdA1FaEAE6c5xPs04ie4KB1GN/S/2
lBe8NuF7bY1mQLwGSLprbyGdZQKBgQD0aF6ugk6DoR6aglhLU1xUPc52z1DDCCUt
9Dy22M+XkHa7qgiRNusMsFFizkFv0GwRRRFOiJaAOAvkiFFj8OxbvMgbCym3sA9q
YQDLF+vlqzaC3ZCwWOe/AOUltAKHvfKaRrXYTOC1862tk22EW6hrJZgsW8FqF4x4
8anOBRprtQKBgQDXBvL/TZ4pc3oYhlEYAKiaIZaWtW4vZtK4VWvuyzexEDQPh96A
WfkqMiGOuSYKWKAi3nLyluHDI5/FKHUSTtTgKIHSPX/8l76x6poCsT0AjbVfOu/2
RHpP/gb8igiRrno50GSBomIhHFIsew3QfQ83meUp27u4AsTKp021qKqvuQKBgCpD
piPdSsB+azFi2uvjtXKn4X0wKpIfZXaF5r3jzjoydCXNqH+cFJd0Ig7JBg3U5+sw
m2aOPiBcEMprPE/hCK5wfdYXXxZxrqjBr4ZvU466xclpkSy9ow2nlPipIUrh8QL2
uVl3KeCtC9qZRPX/d6dXr/HzyAWVnugHOkrzHPeFAoGBALoTlh9NYwPURJZHQip5
gxlqxK8h0fs4wDg8l1ZYD0ytgv2buEEGt7BOpzSlEgBtmbUk6s/DYjV+qhWki1Z1
on9rI3welIcf2R5ZfxQxIVkX/TT6hYi9GI7jGcZJWNyybsfOKWnMt73FONRiGMau
Qlz0xo1NyHqXj/hqUW+eENkV
-----END PRIVATE KEY-----"
                .as_bytes()
                .to_owned(),
        )
        .unwrap();

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some(token_details.token.unwrap()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // --- Perform API call with valid token of non-existent user - Should fail ---

        let token_details =
            token::generate_jwt_token(Uuid::new_v4(), state.jwt.max_age, &state.jwt.private_key)
                .unwrap();

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some(token_details.token.unwrap()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // --- Perform API call with token of non-verified user - Should fail ---

        let token_details =
            token::generate_jwt_token(JANE.id, state.jwt.max_age, &state.jwt.private_key).unwrap();

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some(token_details.token.unwrap()),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;

        // --- Perform API call with user that logged out - Should fail ---

        let token = login(&JANE, state).await;

        logout(token.clone(), &app).await;

        let _ = execute_request(
            api_path,
            method.clone(),
            None,
            payload.clone(),
            Some(token),
            StatusCode::UNAUTHORIZED,
            &app,
        )
        .await;
    }
}
