use tracing::Span;
use tracing_subscriber::{EnvFilter, Registry, layer::SubscriberExt, util::SubscriberInitExt};

// ---------------------------------------------------------------------------
// init_telemetry
// ---------------------------------------------------------------------------

fn log_filter() -> EnvFilter {
    let base = match EnvFilter::try_from_default_env() {
        Ok(filter) => filter,
        Err(_) => EnvFilter::new("info"),
    };
    quiet_noisy_targets(base)
}

/// russh WARNs every `winadj@putty.projects.tartarus.org` request, a PuTTY
/// keepalive it already answers correctly, about 10,000 lines a day and more
/// than half of all WARN. Its ERROR lines stay. This wins over `RUST_LOG` for
/// that one target, so debugging russh means removing this line.
fn quiet_noisy_targets(filter: EnvFilter) -> EnvFilter {
    filter.add_directive(
        "russh::server::encrypted=error"
            .parse()
            .expect("the directive is a valid literal"),
    )
}

#[cfg(feature = "otel")]
mod init {
    use std::sync::atomic::{AtomicBool, Ordering};

    use super::{Registry, SubscriberExt, SubscriberInitExt, log_filter};

    use anyhow::anyhow;
    use opentelemetry::global;
    use opentelemetry_otlp::{LogExporter, MetricExporter, SpanExporter};
    use opentelemetry_sdk::{
        Resource,
        logs::SdkLoggerProvider,
        metrics::{PeriodicReader, SdkMeterProvider},
        propagation::TraceContextPropagator,
        trace::{Sampler, SdkTracerProvider},
    };

    #[must_use]
    pub struct TelemetryGuard {
        tracer_provider: SdkTracerProvider,
        logger_provider: SdkLoggerProvider,
        meter_provider: SdkMeterProvider,
        shutdown: AtomicBool,
    }

    impl TelemetryGuard {
        pub fn shutdown(&self) -> anyhow::Result<()> {
            if self.shutdown.swap(true, Ordering::SeqCst) {
                return Ok(());
            }

            let mut errors = Vec::new();

            if let Err(err) = self.tracer_provider.shutdown() {
                errors.push(format!("trace shutdown failed: {err}"));
            }
            if let Err(err) = self.logger_provider.shutdown() {
                errors.push(format!("log shutdown failed: {err}"));
            }
            if let Err(err) = self.meter_provider.shutdown() {
                errors.push(format!("metric shutdown failed: {err}"));
            }

            if errors.is_empty() {
                Ok(())
            } else {
                Err(anyhow!(errors.join("; ")))
            }
        }
    }

    impl Drop for TelemetryGuard {
        fn drop(&mut self) {
            if let Err(err) = self.shutdown() {
                eprintln!("telemetry shutdown failed: {err}");
            }
        }
    }

    pub fn init_telemetry(service_name: &str) -> anyhow::Result<Option<TelemetryGuard>> {
        let otlp_endpoint = std::env::var("OTEL_EXPORTER_OTLP_ENDPOINT").unwrap_or_default();
        let enabled = !otlp_endpoint.is_empty();

        if !enabled {
            Registry::default()
                .with(log_filter())
                .with(
                    tracing_subscriber::fmt::layer()
                        .with_file(true)
                        .with_line_number(true),
                )
                .try_init()?;
            return Ok(None);
        }

        global::set_text_map_propagator(TraceContextPropagator::new());

        let resource = Resource::builder()
            .with_service_name(service_name.to_string())
            .build();

        // 1. Tracer
        let span_exporter = SpanExporter::builder().with_tonic().build()?;
        let tracer_provider = SdkTracerProvider::builder()
            .with_batch_exporter(span_exporter)
            .with_sampler(Sampler::AlwaysOn)
            .with_resource(resource.clone())
            .build();
        global::set_tracer_provider(tracer_provider.clone());
        let tracer =
            opentelemetry::trace::TracerProvider::tracer(&tracer_provider, service_name.to_owned());

        // 2. Logger
        let log_exporter = LogExporter::builder().with_tonic().build()?;
        let logger_provider = SdkLoggerProvider::builder()
            .with_batch_exporter(log_exporter)
            .with_resource(resource.clone())
            .build();
        let log_layer = opentelemetry_appender_tracing::layer::OpenTelemetryTracingBridge::new(
            &logger_provider,
        );

        // 3. Metrics
        let metric_exporter = MetricExporter::builder().with_tonic().build()?;
        let meter_provider = SdkMeterProvider::builder()
            .with_reader(PeriodicReader::builder(metric_exporter).build())
            .with_resource(resource)
            .build();
        global::set_meter_provider(meter_provider.clone());

        // Combine and set global subscriber
        Registry::default()
            .with(log_filter())
            .with(
                tracing_subscriber::fmt::layer()
                    .with_file(true)
                    .with_line_number(true),
            )
            .with(tracing_opentelemetry::layer().with_tracer(tracer))
            .with(log_layer)
            .try_init()?;

        Ok(Some(TelemetryGuard {
            tracer_provider,
            logger_provider,
            meter_provider,
            shutdown: AtomicBool::new(false),
        }))
    }
}

#[cfg(not(feature = "otel"))]
mod init {
    use super::{Registry, SubscriberExt, SubscriberInitExt, log_filter};

    #[must_use]
    pub struct TelemetryGuard;

    pub fn init_telemetry(_service_name: &str) -> anyhow::Result<Option<TelemetryGuard>> {
        Registry::default()
            .with(log_filter())
            .with(
                tracing_subscriber::fmt::layer()
                    .with_file(true)
                    .with_line_number(true),
            )
            .try_init()?;
        Ok(None)
    }
}

pub use init::{TelemetryGuard, init_telemetry};

// ---------------------------------------------------------------------------
// HTTP telemetry middleware (axum)
// ---------------------------------------------------------------------------

use axum::{
    extract::{MatchedPath, Request},
    middleware::Next,
    response::Response,
};
use reqwest::{RequestBuilder, Response as ReqwestResponse};
use tracing::{Instrument, field};

pub async fn http_telemetry_middleware(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_owned();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
        // Never the raw path: scanner traffic would mint one span name per probe.
        .unwrap_or("unmatched")
        .to_owned();

    #[cfg(feature = "otel")]
    let parent_cx = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract(&opentelemetry_http::HeaderExtractor(req.headers()))
    });

    let span = tracing::info_span!(
        "http.server.request",
        "otel.name" = field::Empty,
        "otel.kind" = "server",
        "otel.status_code" = field::Empty,
        "http.request.method" = %method,
        "url.path" = %path,
        "http.route" = %route,
        "http.response.status_code" = field::Empty,
        "error.type" = field::Empty,
    );
    span.record("otel.name", field::display(format!("{method} {route}")));

    #[cfg(feature = "otel")]
    {
        use tracing_opentelemetry::OpenTelemetrySpanExt;
        let _ = span.set_parent(parent_cx);
    }

    let response = next.run(req).instrument(span.clone()).await;
    record_response_status(&span, response.status().as_u16());
    response
}

// ---------------------------------------------------------------------------
// Span helpers (always available — pure tracing, no OT deps)
// ---------------------------------------------------------------------------

fn record_response_status(span: &Span, status_code: u16) {
    span.record("http.response.status_code", field::display(status_code));

    if status_code >= 500 {
        record_error(span, status_code);
    }
}

fn record_error(span: &Span, error_type: impl std::fmt::Display) {
    span.record("otel.status_code", "ERROR");
    span.record("error.type", field::display(error_type));
}

pub fn mark_span_error(span: &Span, error_type: impl std::fmt::Display) {
    record_error(span, error_type);
}

pub fn mark_current_span_error(error_type: impl std::fmt::Display) {
    record_error(&Span::current(), error_type);
}

#[macro_export]
macro_rules! error_span {
    ($error_type:expr, $($arg:tt)*) => {{
        $crate::telemetry::mark_current_span_error($error_type);
        tracing::error!(error.type = $error_type, $($arg)*);
    }};
}

// ---------------------------------------------------------------------------
// TracedExt — HTTP client with span propagation
// ---------------------------------------------------------------------------

/// The URL an outbound span may carry: scheme, host, port, and path only.
/// Spans are stored in VictoriaTraces where anyone with Grafana reads them,
/// and Google APIs take their key as `?key=`, so the query (and fragment)
/// never leave this function.
fn span_url(url: &reqwest::Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

/// A client span's name: the method and the host (with an explicit port),
/// never the path. Spanmetrics keys its series on the name, and a path per
/// job posting or news item minted thousands of them; the path stays in
/// `url.full`.
fn client_span_name(method: &reqwest::Method, url: &reqwest::Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(port) => format!("{method} {host}:{port}"),
        None => format!("{method} {host}"),
    }
}

pub trait TracedExt {
    fn send_traced(
        self,
    ) -> impl std::future::Future<Output = reqwest::Result<ReqwestResponse>> + Send;
}

impl TracedExt for RequestBuilder {
    async fn send_traced(self) -> reqwest::Result<ReqwestResponse> {
        let (client, request) = self.build_split();
        #[cfg(feature = "otel")]
        let mut request = request?;
        #[cfg(not(feature = "otel"))]
        let request = request?;
        let method = request.method().clone();
        let url = span_url(request.url());
        let name = client_span_name(&method, request.url());
        let server_address = request.url().host_str().unwrap_or_default().to_owned();
        let span = tracing::info_span!(
            "http.client.request",
            "otel.name" = %name,
            "otel.kind" = "client",
            "otel.status_code" = field::Empty,
            "http.request.method" = %method,
            "http.response.status_code" = field::Empty,
            "url.full" = %url,
            "server.address" = %server_address,
            "error.type" = field::Empty,
        );

        #[cfg(feature = "otel")]
        {
            use tracing_opentelemetry::OpenTelemetrySpanExt;
            let cx = span.context();
            opentelemetry::global::get_text_map_propagator(|propagator| {
                propagator.inject_context(
                    &cx,
                    &mut opentelemetry_http::HeaderInjector(request.headers_mut()),
                );
            });
        }

        let response = async { client.execute(request).await }
            .instrument(span.clone())
            .await;

        match response {
            Ok(response) => {
                record_response_status(&span, response.status().as_u16());
                response.error_for_status()
            }
            Err(err) => {
                record_error(&span, "transport");
                Err(err)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Database pool checkout
// ---------------------------------------------------------------------------

/// How a pool checkout in `Db::get` ended: a connection came back, or the
/// pool gave up (the 5s wait timeout, or a backend that would not connect).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbCheckout {
    Ok,
    Failed,
}

#[cfg(feature = "otel")]
mod db_metrics {
    use std::sync::OnceLock;

    use opentelemetry::{
        KeyValue, global,
        metrics::{Histogram, ObservableGauge},
    };

    use super::DbCheckout;

    fn db_checkout_seconds() -> &'static Histogram<f64> {
        static METRIC: OnceLock<Histogram<f64>> = OnceLock::new();
        METRIC.get_or_init(|| {
            global::meter("late-core")
                .f64_histogram("late_db_checkout_seconds")
                .with_description(
                    "Time waiting for a pooled Postgres connection in Db::get, by outcome",
                )
                .with_unit("s")
                // The pool's wait timeout is 5s; the top bucket catches it.
                .with_boundaries(vec![
                    0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
                ])
                .build()
        })
    }

    fn db_checkout_label(outcome: DbCheckout) -> &'static str {
        match outcome {
            DbCheckout::Ok => "ok",
            DbCheckout::Failed => "failed",
        }
    }

    pub fn record_db_checkout(outcome: DbCheckout, seconds: f64) {
        db_checkout_seconds().record(
            seconds,
            &[KeyValue::new("outcome", db_checkout_label(outcome))],
        );
    }

    /// Report the pool's shape on every metric export: connections in use
    /// and idle, the size ceiling, and futures queued for a connection. The
    /// callbacks read `Pool::status`, a lock-free snapshot, so no task runs
    /// between exports. Call once per process, after `init_telemetry`.
    pub fn observe_db_pool(pool: deadpool_postgres::Pool) {
        static GAUGES: OnceLock<(ObservableGauge<u64>, ObservableGauge<u64>)> = OnceLock::new();
        let waiters_pool = pool.clone();
        GAUGES.get_or_init(|| {
            let meter = global::meter("late-core");
            let connections = meter
                .u64_observable_gauge("late_db_pool_connections")
                .with_description("Pooled Postgres connections by state, and the pool ceiling")
                .with_callback(move |observer| {
                    let status = pool.status();
                    let idle = status.available as u64;
                    let in_use = (status.size - status.available) as u64;
                    observer.observe(in_use, &[KeyValue::new("state", "in_use")]);
                    observer.observe(idle, &[KeyValue::new("state", "idle")]);
                    observer.observe(status.max_size as u64, &[KeyValue::new("state", "max")]);
                })
                .build();
            let waiters = meter
                .u64_observable_gauge("late_db_pool_waiters")
                .with_description("Callers queued in Db::get for a pooled Postgres connection")
                .with_callback(move |observer| {
                    observer.observe(waiters_pool.status().waiting as u64, &[]);
                })
                .build();
            (connections, waiters)
        });
    }
}

#[cfg(not(feature = "otel"))]
mod db_metrics {
    use super::DbCheckout;

    pub fn record_db_checkout(_outcome: DbCheckout, _seconds: f64) {}
    pub fn observe_db_pool(_pool: deadpool_postgres::Pool) {}
}

pub use db_metrics::{observe_db_pool, record_db_checkout};

#[cfg(test)]
#[path = "telemetry_test.rs"]
mod telemetry_test;
