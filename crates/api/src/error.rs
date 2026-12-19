use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use domain::{DomainError, ErrorBody, ErrorDetail};

#[derive(Debug)]
pub struct ApiError {
    pub error: DomainError,
    pub request_id: String,
}

impl ApiError {
    pub fn new(error: DomainError, request_id: impl Into<String>) -> Self {
        Self {
            error,
            request_id: request_id.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = StatusCode::from_u16(self.error.status_code())
            .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let body = ErrorBody {
            error: ErrorDetail {
                code: self.error.code().into(),
                message: self.error.to_string(),
                request_id: self.request_id,
            },
        };
        (status, Json(body)).into_response()
    }
}
