//! GitHub integration utilities for cargo-kiln
//!
//! Provides functions for integrating cargo-kiln reports with GitHub
//! workflows, including PR comments and issue creation.

use std::{env, sync::Arc};

use anyhow::{Context, Result};
use rustls::{ClientConfig, crypto::CryptoProvider};
use rustls_platform_verifier::BuilderVerifierExt;
use serde::{Deserialize, Serialize};

use crate::formatters::{
    MarkdownFormatter, MarkdownReportGenerator, create_github_pr_comment,
    html::{DocumentationReportData, RequirementData, SafetyReportData},
};

/// The crypto provider for cargo-kiln's HTTPS client: aws-lc-rs, whose
/// default key-exchange groups put the hybrid post-quantum X25519MLKEM768
/// first (owner decision pqc-tls, 2026-12-12). Named explicitly so the
/// client never depends on which provider another crate in the graph
/// installs as the process default.
fn tls_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::aws_lc_rs::default_provider())
}

/// The client's TLS configuration: [`tls_provider`] and the platform's
/// certificate verifier.
fn tls_config() -> Result<ClientConfig> {
    Ok(ClientConfig::builder_with_provider(tls_provider())
        .with_safe_default_protocol_versions()
        .context("TLS protocol versions for the aws-lc-rs provider")?
        .with_platform_verifier()
        .context("Platform certificate verifier")?
        .with_no_client_auth())
}

/// The HTTPS client cargo-kiln uses for the GitHub API.
fn http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls_config()?)
        .build()
        .context("Failed to build the HTTPS client")
}

/// GitHub context information from environment variables
#[derive(Debug, Clone)]
pub struct GitHubContext {
    pub token: String,
    pub repository: String,
    pub pr_number: Option<u32>,
    pub sha: Option<String>,
    pub workflow: Option<String>,
}

impl GitHubContext {
    /// Create GitHub context from environment variables (GitHub Actions)
    pub fn from_env() -> Option<Self> {
        let token = env::var("GITHUB_TOKEN").ok()?;
        let repository = env::var("GITHUB_REPOSITORY").ok()?;

        Some(Self {
            token,
            repository,
            pr_number: env::var("GITHUB_PR_NUMBER").ok().and_then(|s| s.parse().ok()),
            sha: env::var("GITHUB_SHA").ok(),
            workflow: env::var("GITHUB_WORKFLOW").ok(),
        })
    }

    /// Check if we're running in a PR context
    pub fn is_pr(&self) -> bool {
        self.pr_number.is_some()
    }
}

/// Post a safety verification report as a GitHub PR comment
pub async fn post_safety_report_comment(
    context: &GitHubContext,
    report: &SafetyReportData,
) -> Result<()> {
    if !context.is_pr() {
        return Err(anyhow::anyhow!("Not running in a PR context"));
    }

    let formatter = MarkdownFormatter::github();
    let report_markdown = MarkdownReportGenerator::safety_report(report, &formatter)?;

    // Create sections for collapsible details
    let mut details = vec![];

    // Add test details if there are failures
    if report.test_summary.failed_tests > 0 {
        details.push((
            "Failed Tests Details",
            "See test output for detailed failure information",
        ));
    }

    // Format recommendations if any
    let recommendations = if !report.recommendations.is_empty() {
        Some(
            report
                .recommendations
                .iter()
                .enumerate()
                .map(|(i, r)| format!("{}. {}", i + 1, r))
                .collect::<Vec<_>>()
                .join("\n"),
        )
    } else {
        None
    };

    // Add recommendations to details if present
    if let Some(ref rec_text) = recommendations {
        details.push(("Recommendations", rec_text));
    }

    // Build comment
    let comment = create_github_pr_comment(
        "🛡️ Safety Verification Report",
        &format!(
            "Overall compliance: **{:.1}%** {}",
            report.overall_compliance,
            get_status_emoji(report.overall_compliance)
        ),
        details,
    );

    post_pr_comment(context, &comment).await
}

/// Post a requirements matrix as a GitHub PR comment
pub async fn post_requirements_comment(
    context: &GitHubContext,
    requirements: &[RequirementData],
) -> Result<()> {
    if !context.is_pr() {
        return Err(anyhow::anyhow!("Not running in a PR context"));
    }

    let formatter = MarkdownFormatter::github();
    let matrix_markdown = MarkdownReportGenerator::requirements_matrix(requirements, &formatter)?;

    // For large matrices, truncate and provide a link
    let comment = if matrix_markdown.len() > 65000 {
        // GitHub comment limit
        create_github_pr_comment(
            "📋 Requirements Traceability Matrix",
            "Matrix too large for comment. See workflow artifacts for full report.",
            vec![],
        )
    } else {
        matrix_markdown
    };

    post_pr_comment(context, &comment).await
}

/// Post documentation compliance report as a GitHub PR comment
pub async fn post_documentation_comment(
    context: &GitHubContext,
    report: &DocumentationReportData,
) -> Result<()> {
    if !context.is_pr() {
        return Err(anyhow::anyhow!("Not running in a PR context"));
    }

    let formatter = MarkdownFormatter::github();
    let report_markdown = MarkdownReportGenerator::documentation_report(report, &formatter)?;

    post_pr_comment(context, &report_markdown).await
}

/// Post a comment to a GitHub PR
async fn post_pr_comment(context: &GitHubContext, comment: &str) -> Result<()> {
    let pr_number = context.pr_number.ok_or_else(|| anyhow::anyhow!("No PR number available"))?;

    let url = format!(
        "https://api.github.com/repos/{}/issues/{}/comments",
        context.repository, pr_number
    );

    #[derive(Serialize)]
    struct CommentPayload {
        body: String,
    }

    let payload = CommentPayload {
        body: comment.to_string(),
    };

    let client = http_client()?;
    let response = client
        .post(&url)
        .header("Authorization", format!("token {}", context.token))
        .header("Accept", "application/vnd.github.v3+json")
        .header("User-Agent", "cargo-kiln")
        .json(&payload)
        .send()
        .await
        .context("Failed to post GitHub comment")?;

    let status = response.status();
    if !status.is_success() {
        let error_text = response.text().await?;
        return Err(anyhow::anyhow!(
            "GitHub API error: {} - {}",
            status,
            error_text
        ));
    }

    Ok(())
}

/// Get status emoji based on percentage
fn get_status_emoji(percentage: f64) -> &'static str {
    match percentage {
        p if p >= 95.0 => "✅",
        p if p >= 85.0 => "🟢",
        p if p >= 70.0 => "🟡",
        p if p >= 50.0 => "🟠",
        _ => "🔴",
    }
}

/// Generate a GitHub Actions workflow summary
pub fn generate_workflow_summary(
    requirements: Option<&[RequirementData]>,
    safety_report: Option<&SafetyReportData>,
    documentation_report: Option<&DocumentationReportData>,
) -> Result<String> {
    let mut summary = String::new();

    summary.push_str("# Kiln Verification Summary\n\n");

    // Requirements summary
    if let Some(reqs) = requirements {
        let total = reqs.len();
        let implemented = reqs.iter().filter(|r| !r.implementations.is_empty()).count();
        let coverage = if total > 0 { (implemented as f64 / total as f64) * 100.0 } else { 0.0 };

        summary.push_str(&format!(
            "## 📋 Requirements\n- Total: {}\n- Coverage: {:.1}%\n\n",
            total, coverage
        ));
    }

    // Safety summary
    if let Some(safety) = safety_report {
        summary.push_str(&format!(
            "## 🛡️ Safety\n- Compliance: {:.1}% {}\n- Tests: {} passed, {} failed\n\n",
            safety.overall_compliance,
            get_status_emoji(safety.overall_compliance),
            safety.test_summary.passed_tests,
            safety.test_summary.failed_tests
        ));
    }

    // Documentation summary
    if let Some(docs) = documentation_report {
        summary.push_str(&format!(
            "## 📚 Documentation\n- Compliance: {:.1}% {}\n- Violations: {} ({} critical)\n\n",
            docs.overall_compliance,
            get_status_emoji(docs.overall_compliance),
            docs.total_violations,
            docs.critical_violations
        ));
    }

    Ok(summary)
}

/// Configuration for GitHub integration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitHubConfig {
    /// Post comments on PRs
    pub post_comments: bool,

    /// Update existing comments instead of creating new ones
    pub update_comments: bool,

    /// Fail workflow if compliance is below threshold
    pub fail_on_low_compliance: bool,

    /// Minimum compliance percentage required
    pub min_compliance: f64,

    /// Create issues for critical violations
    pub create_issues: bool,
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use rustls::{
        ClientConnection, NamedGroup, RootCertStore, ServerConfig, ServerConnection,
        client::WebPkiServerVerifier,
        pki_types::{CertificateDer, PrivateKeyDer, ServerName, pem::PemObject},
    };

    use super::*;

    const CERT: &[u8] = include_bytes!("../../tests/data/tls-test-cert.pem");
    const KEY: &[u8] = include_bytes!("../../tests/data/tls-test-key.pem");

    /// Runs a TLS handshake in memory between a client using
    /// `client_provider` and a server using aws-lc-rs's defaults, and
    /// returns the key-exchange group the client negotiated.
    fn negotiated_group(client_provider: Arc<CryptoProvider>) -> NamedGroup {
        let cert = CertificateDer::from_pem_slice(CERT).expect("test cert");
        let key = PrivateKeyDer::from_pem_slice(KEY).expect("test key");

        let server_config = ServerConfig::builder_with_provider(tls_provider())
            .with_safe_default_protocol_versions()
            .expect("server versions")
            .with_no_client_auth()
            .with_single_cert(vec![cert.clone()], key)
            .expect("server cert");

        let mut roots = RootCertStore::empty();
        roots.add(cert).expect("test root");
        let verifier =
            WebPkiServerVerifier::builder_with_provider(Arc::new(roots), client_provider.clone())
                .build()
                .expect("verifier");
        let client_config = ClientConfig::builder_with_provider(client_provider)
            .with_safe_default_protocol_versions()
            .expect("client versions")
            .dangerous()
            .with_custom_certificate_verifier(verifier)
            .with_no_client_auth();

        let mut client = ClientConnection::new(
            Arc::new(client_config),
            ServerName::try_from("localhost").expect("name"),
        )
        .expect("client");
        let mut server = ServerConnection::new(Arc::new(server_config)).expect("server");

        let mut buf = Vec::new();
        while client.is_handshaking() || server.is_handshaking() {
            buf.clear();
            client.write_tls(&mut buf).expect("client write");
            server.read_tls(&mut buf.as_slice()).expect("server read");
            server.process_new_packets().expect("server handshake");
            buf.clear();
            server.write_tls(&mut buf).expect("server write");
            client.read_tls(&mut buf.as_slice()).expect("client read");
            client.process_new_packets().expect("client handshake");
        }
        // Application data flows, so the handshake really completed.
        client.writer().write_all(b"ping").expect("client data");
        buf.clear();
        client.write_tls(&mut buf).expect("client write");
        server.read_tls(&mut buf.as_slice()).expect("server read");
        server.process_new_packets().expect("server data");
        let mut got = [0u8; 4];
        server.reader().read_exact(&mut got).expect("server data read");
        assert_eq!(&got, b"ping");

        client.negotiated_key_exchange_group().expect("negotiated group").name()
    }

    /// Fails if cargo-kiln's client falls back to a classical key exchange
    /// against a server that offers the hybrid post-quantum group.
    #[test]
    fn client_negotiates_x25519mlkem768() {
        assert_eq!(negotiated_group(tls_provider()), NamedGroup::X25519MLKEM768);
    }

    /// Control: a client restricted to classical X25519 negotiates X25519
    /// with the same server, so the test above can tell the two apart.
    #[test]
    fn classical_only_client_is_detected() {
        let mut classical = rustls::crypto::aws_lc_rs::default_provider();
        classical.kx_groups = vec![rustls::crypto::aws_lc_rs::kx_group::X25519];
        assert_eq!(negotiated_group(Arc::new(classical)), NamedGroup::X25519);
    }

    #[test]
    fn http_client_builds_with_the_aws_lc_rs_config() {
        http_client().expect("client");
    }
}
