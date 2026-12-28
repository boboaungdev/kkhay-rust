use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, CONTENT_TYPE};
use std::time::Duration;

use crate::error::KkhayError;
use crate::types::{
    CreateInvoiceRequest, CreateInvoiceResponse, GetInvoiceResponse, HealthResponse,
    ListInvoicesQuery, ListInvoicesResponse,
};

#[derive(Clone, Debug)]
pub struct KkhayClient {
    api_key: String,
    base_url: String,
    http: reqwest::Client,
}

impl KkhayClient {
    pub const VERSION: &'static str = "1.0.5";

    /// Create a new K Khay Gateway Client instance.
    pub fn new(api_key: impl Into<String>) -> Result<Self, KkhayError> {
        Self::with_options(api_key, "https://api.kkhay.com", Duration::from_secs(30))
    }

    /// Create a client with custom base URL and timeout.
    pub fn with_options(
        api_key: impl Into<String>,
        base_url: impl Into<String>,
        timeout: Duration,
    ) -> Result<Self, KkhayError> {
        let key = api_key.into().trim().to_string();
        if key.is_empty() {
            return Err(KkhayError::Config("API key cannot be empty".to_string()));
        }

        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(
            "x-api-key",
            HeaderValue::from_str(&key)
                .map_err(|e| KkhayError::Config(format!("Invalid API key characters: {}", e)))?,
        );
        headers.insert(
            "User-Agent",
            HeaderValue::from_static("kkhay-rust/1.0.5"),
        );

        let http = reqwest::Client::builder()
            .timeout(timeout)
            .default_headers(headers)
            .build()?;

        let mut base = base_url.into();
        while base.ends_with('/') {
            base.pop();
        }

        Ok(Self {
            api_key: key,
            base_url: base,
            http,
        })
    }

    /// Returns the configured base URL.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Returns the configured API key.
    pub fn api_key(&self) -> &str {
        &self.api_key
    }

    /// Resolves an API path against the configured base URL.
    pub fn get_url(&self, path: &str) -> String {
        let clean_path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{}", path)
        };

        if self.base_url.ends_with("/api") || self.base_url.contains("api.") {
            format!("{}{}", self.base_url, clean_path)
        } else {
            format!("{}/api{}", self.base_url, clean_path)
        }
    }

    /// Create a new crypto payment invoice.
    pub async fn create_invoice(
        &self,
        request: &CreateInvoiceRequest,
    ) -> Result<CreateInvoiceResponse, KkhayError> {
        if request.price_amount <= 0.0 {
            return Err(KkhayError::Config(
                "price_amount must be greater than 0".to_string(),
            ));
        }

        let url = self.get_url("/v1/gateway/invoices");
        let resp = self
            .http
            .post(&url)
            .header(CONTENT_TYPE, "application/json")
            .json(request)
            .send()
            .await?;

        if resp.status().as_u16() >= 400 {
            return Err(Self::parse_error_response(resp).await);
        }

        let result = resp.json::<CreateInvoiceResponse>().await?;
        Ok(result)
    }

    /// Retrieve an invoice and its blockchain confirmations by UUID.
    pub async fn get_invoice(&self, invoice_id: &str) -> Result<GetInvoiceResponse, KkhayError> {
        let clean_id = invoice_id.trim();
        if clean_id.is_empty() {
            return Err(KkhayError::Config("invoice_id cannot be empty".to_string()));
        }

        let url = self.get_url(&format!("/v1/gateway/invoices/{}", clean_id));
        let resp = self.http.get(&url).send().await?;

        if resp.status().as_u16() >= 400 {
            return Err(Self::parse_error_response(resp).await);
        }

        let result = resp.json::<GetInvoiceResponse>().await?;
        Ok(result)
    }

    /// List and paginate gateway invoices.
    pub async fn list_invoices(
        &self,
        page: Option<u32>,
        limit: Option<u32>,
        status: Option<&str>,
    ) -> Result<ListInvoicesResponse, KkhayError> {
        let query = ListInvoicesQuery {
            page,
            limit,
            status: status.map(|s| s.to_string()),
            invoice_type: None,
            search: None,
        };
        self.list_invoices_with_query(&query).await
    }

    /// List and paginate gateway invoices with full filter support.
    pub async fn list_invoices_with_query(
        &self,
        query: &ListInvoicesQuery,
    ) -> Result<ListInvoicesResponse, KkhayError> {
        let url = self.get_url("/v1/gateway/invoices");
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(p) = query.page {
            params.push(("page", p.to_string()));
        }
        if let Some(l) = query.limit {
            params.push(("limit", l.to_string()));
        }
        if let Some(ref s) = query.status {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                params.push(("status", trimmed.to_string()));
            }
        }
        if let Some(ref t) = query.invoice_type {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                params.push(("type", trimmed.to_string()));
            }
        }
        if let Some(ref q) = query.search {
            let trimmed = q.trim();
            if !trimmed.is_empty() {
                params.push(("search", trimmed.to_string()));
            }
        }

        let resp = self.http.get(&url).query(&params).send().await?;
        if resp.status().as_u16() >= 400 {
            return Err(Self::parse_error_response(resp).await);
        }

        let result = resp.json::<ListInvoicesResponse>().await?;
        Ok(result)
    }

    /// Check health status of the Gateway API.
    pub async fn check_health(&self) -> Result<HealthResponse, KkhayError> {
        let url = self.get_url("/health");
        let resp = self.http.get(&url).send().await?;

        if resp.status().as_u16() >= 400 {
            return Err(Self::parse_error_response(resp).await);
        }

        let result = resp.json::<HealthResponse>().await?;
        Ok(result)
    }

    async fn parse_error_response(resp: reqwest::Response) -> KkhayError {
        let status = resp.status().as_u16();
        let header_retry_after = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok())
            .filter(|&n| n > 0);

        let body = resp.text().await.unwrap_or_default();
        let parsed_json: Option<serde_json::Value> = serde_json::from_str(&body).ok();

        let code = parsed_json
            .as_ref()
            .and_then(|v| v.get("code"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let message = parsed_json
            .as_ref()
            .and_then(|v| {
                v.get("message")
                    .or_else(|| v.get("error"))
                    .and_then(|m| m.as_str())
            })
            .map(|s| s.to_string())
            .unwrap_or(body);

        let retry_after = header_retry_after.or_else(|| {
            parsed_json
                .as_ref()
                .and_then(|v| v.get("retryAfter"))
                .and_then(|v| v.as_u64())
                .filter(|&n| n > 0)
        });

        KkhayError::Api {
            status,
            message,
            code,
            retry_after,
        }
    }
}
