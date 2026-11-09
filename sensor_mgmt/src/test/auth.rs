#[cfg(test)]
pub mod tests {
    use crate::authentication::token::generate_jwt_token;
    use crate::authentication::token_cache::register_token;
    use crate::state::AppState;
    use crate::test::users::tests::TestUser;
    use crate::test::utils::tests::execute_request;
    use actix_http::body::BoxBody;
    use actix_http::{Method, Request};
    use actix_web::dev::{Service, ServiceResponse};
    use actix_web::http::StatusCode;
    use serde_json::Value;

    /// Function to mock a successfully auth via IDP.
    /// Just generates and registers a login token.
    pub async fn login(user: &TestUser, state: &AppState) -> String {
        let token = match generate_jwt_token(user.id, state.jwt.max_age, &state.jwt.private_key) {
            Ok(t) => t,
            Err(err) => panic!("failed to create jwt with: {}", err),
        };
        register_token(token.token_uuid, token.clone());

        token.token.unwrap()
    }

    pub async fn logout(
        token: String,
        app: impl Service<Request, Response = ServiceResponse<BoxBody>, Error = actix_web::Error>,
    ) -> () {
        let _ = execute_request(
            "/auth/logout",
            Method::GET,
            None,
            None::<Value>,
            Some(token.clone()),
            StatusCode::OK,
            &app,
        )
        .await;
    }
}
