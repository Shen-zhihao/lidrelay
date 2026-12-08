use super::config::{ProviderKind, ResolvedTarget};
use super::protocol::TokenUsage;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const RECENT_LIMIT: usize = 20;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestSummary {
    pub id: u64,
    pub time: u64,
    pub alias: String,
    pub provider_id: String,
    pub provider_name: String,
    pub upstream_model: String,
    pub upstream_request_id: Option<String>,
    pub status: u16,
    pub duration_ms: u64,
    pub termination: &'static str,
    pub billing: ProviderKind,
    pub account_name: Option<String>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub reason: Option<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BillingUsage {
    pub billing: ProviderKind,
    pub requests: u64,
    pub known_token_requests: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsage {
    pub provider_id: String,
    pub provider_name: String,
    pub requests: u64,
    pub completed: u64,
    pub failed: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub total_duration_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub alias: String,
    pub provider_id: String,
    pub upstream_model: String,
    pub requests: u64,
    pub completed: u64,
    pub failed: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub total_duration_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    pub requests: u64,
    pub completed: u64,
    pub failed: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub cache_read_tokens: Option<u64>,
    pub cache_write_tokens: Option<u64>,
    pub reasoning_tokens: Option<u64>,
    pub total_duration_ms: u64,
    pub billing: Vec<BillingUsage>,
    pub providers: Vec<ProviderUsage>,
    pub models: Vec<ModelUsage>,
    pub recent: VecDeque<RequestSummary>,
}

#[derive(Default)]
pub struct Metrics(Mutex<UsageSummary>);

pub struct Delivery {
    metrics: Arc<Metrics>,
    summary: RequestSummary,
    started: Instant,
}

impl Metrics {
    pub fn begin(
        self: &Arc<Self>,
        alias: &str,
        target: &ResolvedTarget,
        account_name: Option<String>,
    ) -> Delivery {
        let mut usage = self.0.lock().unwrap_or_else(|error| error.into_inner());
        usage.requests += 1;
        let summary = RequestSummary {
            id: usage.requests,
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |duration| duration.as_millis() as u64),
            alias: alias.into(),
            provider_id: target.provider.id.clone(),
            provider_name: target.provider.name.clone(),
            upstream_model: target.upstream_model.clone(),
            upstream_request_id: None,
            status: 0,
            duration_ms: 0,
            termination: "pending",
            billing: target.provider.kind,
            account_name,
            input_tokens: None,
            output_tokens: None,
            cache_read_tokens: None,
            cache_write_tokens: None,
            reasoning_tokens: None,
            reason: None,
        };
        usage.recent.push_front(summary.clone());
        usage.recent.truncate(RECENT_LIMIT);
        provider_usage(&mut usage, &summary.provider_id, &summary.provider_name).requests += 1;
        model_usage(
            &mut usage,
            &summary.alias,
            &summary.provider_id,
            &summary.upstream_model,
        )
        .requests += 1;
        billing(&mut usage, summary.billing).requests += 1;
        Delivery {
            metrics: self.clone(),
            summary,
            started: Instant::now(),
        }
    }

    pub fn usage(&self) -> UsageSummary {
        self.0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }
}

impl Delivery {
    pub fn headers(&mut self, status: u16, request_id: Option<String>) {
        self.summary.status = status;
        self.summary.upstream_request_id = request_id;
        self.update_recent();
    }

    pub fn is_plan(&self) -> bool {
        self.summary.billing == ProviderKind::ChatgptPlan
    }

    pub fn finish(
        &mut self,
        termination: &'static str,
        counts: TokenUsage,
        reason: Option<&'static str>,
    ) {
        if self.summary.termination != "pending" {
            return;
        }
        self.summary.termination = termination;
        self.summary.duration_ms = self.started.elapsed().as_millis() as u64;
        self.summary.input_tokens = counts.input;
        self.summary.output_tokens = counts.output;
        self.summary.cache_read_tokens = counts.cache_read;
        self.summary.cache_write_tokens = counts.cache_write;
        self.summary.reasoning_tokens = counts.reasoning;
        self.summary.reason = reason;
        let mut usage = self
            .metrics
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if termination == "completed" {
            usage.completed += 1;
        } else {
            usage.failed += 1;
        }
        usage.total_duration_ms = usage
            .total_duration_ms
            .saturating_add(self.summary.duration_ms);
        {
            let provider = provider_usage(
                &mut usage,
                &self.summary.provider_id,
                &self.summary.provider_name,
            );
            if termination == "completed" {
                provider.completed += 1;
            } else {
                provider.failed += 1;
            }
            provider.total_duration_ms = provider
                .total_duration_ms
                .saturating_add(self.summary.duration_ms);
            add_tokens(&mut provider.input_tokens, counts.input);
            add_tokens(&mut provider.output_tokens, counts.output);
            add_tokens(&mut provider.cache_read_tokens, counts.cache_read);
            add_tokens(&mut provider.cache_write_tokens, counts.cache_write);
            add_tokens(&mut provider.reasoning_tokens, counts.reasoning);
        }
        {
            let model = model_usage(
                &mut usage,
                &self.summary.alias,
                &self.summary.provider_id,
                &self.summary.upstream_model,
            );
            if termination == "completed" {
                model.completed += 1;
            } else {
                model.failed += 1;
            }
            model.total_duration_ms = model
                .total_duration_ms
                .saturating_add(self.summary.duration_ms);
            add_tokens(&mut model.input_tokens, counts.input);
            add_tokens(&mut model.output_tokens, counts.output);
            add_tokens(&mut model.cache_read_tokens, counts.cache_read);
            add_tokens(&mut model.cache_write_tokens, counts.cache_write);
            add_tokens(&mut model.reasoning_tokens, counts.reasoning);
        }
        add_tokens(&mut usage.input_tokens, counts.input);
        add_tokens(&mut usage.output_tokens, counts.output);
        add_tokens(&mut usage.cache_read_tokens, counts.cache_read);
        add_tokens(&mut usage.cache_write_tokens, counts.cache_write);
        add_tokens(&mut usage.reasoning_tokens, counts.reasoning);
        let billing = billing(&mut usage, self.summary.billing);
        if counts.input.is_some()
            || counts.output.is_some()
            || counts.cache_read.is_some()
            || counts.cache_write.is_some()
            || counts.reasoning.is_some()
        {
            billing.known_token_requests += 1;
        }
        add_tokens(&mut billing.input_tokens, counts.input);
        add_tokens(&mut billing.output_tokens, counts.output);
        add_tokens(&mut billing.cache_read_tokens, counts.cache_read);
        add_tokens(&mut billing.cache_write_tokens, counts.cache_write);
        add_tokens(&mut billing.reasoning_tokens, counts.reasoning);
        update_recent(&mut usage, &self.summary);
    }

    fn update_recent(&self) {
        let mut usage = self
            .metrics
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        update_recent(&mut usage, &self.summary);
    }
}

impl Drop for Delivery {
    fn drop(&mut self) {
        self.finish("cancelled", TokenUsage::default(), None);
    }
}

fn billing(usage: &mut UsageSummary, kind: ProviderKind) -> &mut BillingUsage {
    if let Some(index) = usage.billing.iter().position(|item| item.billing == kind) {
        return &mut usage.billing[index];
    }
    usage.billing.push(BillingUsage {
        billing: kind,
        requests: 0,
        known_token_requests: 0,
        input_tokens: None,
        output_tokens: None,
        cache_read_tokens: None,
        cache_write_tokens: None,
        reasoning_tokens: None,
    });
    usage.billing.last_mut().unwrap()
}

fn provider_usage<'a>(
    usage: &'a mut UsageSummary,
    provider_id: &str,
    provider_name: &str,
) -> &'a mut ProviderUsage {
    if let Some(index) = usage
        .providers
        .iter()
        .position(|item| item.provider_id == provider_id)
    {
        usage.providers[index].provider_name = provider_name.into();
        return &mut usage.providers[index];
    }
    usage.providers.push(ProviderUsage {
        provider_id: provider_id.into(),
        provider_name: provider_name.into(),
        ..ProviderUsage::default()
    });
    usage
        .providers
        .last_mut()
        .expect("provider usage was just inserted")
}

fn model_usage<'a>(
    usage: &'a mut UsageSummary,
    alias: &str,
    provider_id: &str,
    upstream_model: &str,
) -> &'a mut ModelUsage {
    if let Some(index) = usage.models.iter().position(|item| {
        item.alias == alias
            && item.provider_id == provider_id
            && item.upstream_model == upstream_model
    }) {
        return &mut usage.models[index];
    }
    usage.models.push(ModelUsage {
        alias: alias.into(),
        provider_id: provider_id.into(),
        upstream_model: upstream_model.into(),
        ..ModelUsage::default()
    });
    usage
        .models
        .last_mut()
        .expect("model usage was just inserted")
}

fn update_recent(usage: &mut UsageSummary, summary: &RequestSummary) {
    if let Some(entry) = usage.recent.iter_mut().find(|entry| entry.id == summary.id) {
        *entry = summary.clone();
    }
}

fn add_tokens(sum: &mut Option<u64>, value: Option<u64>) {
    if let Some(tokens) = value {
        *sum = Some(sum.unwrap_or(0).saturating_add(tokens));
    }
}

pub fn upstream_request_id(headers: &axum::http::HeaderMap) -> Option<String> {
    let id = [
        "x-request-id",
        "request-id",
        "openai-request-id",
        "x-openai-request-id",
    ]
    .iter()
    .find_map(|name| headers.get(*name))?;
    let digest = Sha256::digest(id.as_bytes());
    Some(URL_SAFE_NO_PAD.encode(&digest[..9]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::config::{Protocol, Provider};

    #[test]
    fn evicting_recent_requests_does_not_reset_totals_or_invent_tokens() {
        let metrics = Arc::new(Metrics::default());
        let mut target = ResolvedTarget {
            provider: Provider {
                id: "test".into(),
                name: "Test".into(),
                kind: ProviderKind::ApiKey,
                protocol: Protocol::Responses,
                base_url: "".into(),
                credential_ref: "".into(),
                auth: crate::gateway::config::ProviderAuth::Auto,
                endpoints: crate::gateway::config::ProviderEndpoints::default(),
                models: Vec::new(),
            },
            upstream_model: "model".into(),
        };
        let mut old = metrics.begin("test/model", &target, None);
        target.provider.kind = ProviderKind::ChatgptPlan;
        for _ in 0..25 {
            metrics.begin("plan/model", &target, None).finish(
                "completed",
                TokenUsage::default(),
                None,
            );
        }
        old.finish(
            "completed",
            TokenUsage {
                input: Some(3),
                output: Some(2),
                cache_read: Some(1),
                ..TokenUsage::default()
            },
            None,
        );
        let usage = metrics.usage();
        assert_eq!(usage.requests, 26);
        assert_eq!(usage.completed, 26);
        assert_eq!(usage.providers.len(), 1);
        assert_eq!(usage.providers[0].requests, 26);
        assert_eq!(usage.providers[0].completed, 26);
        assert_eq!(usage.providers[0].input_tokens, Some(3));
        assert_eq!(usage.models.len(), 2);
        assert_eq!(usage.models[0].alias, "test/model");
        assert_eq!(usage.models[1].requests, 25);
        assert_eq!(usage.recent.len(), 20);
        assert_eq!(usage.input_tokens, Some(3));
        assert_eq!(usage.cache_read_tokens, Some(1));
        assert_eq!(usage.billing[1].input_tokens, None);
    }
}
