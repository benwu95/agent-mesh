use anyhow::{Context, Result, ensure};
use reqwest::{
    Client, Url,
    header::{AUTHORIZATION, HeaderMap, HeaderValue},
    redirect,
};
use std::{env, net::Ipv4Addr, time::Duration};

pub fn checked_url(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).context("invalid URL")?;
    let host = url.host_str().context("URL needs a host")?;
    let local = matches!(host, "localhost" | "[::1]")
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback());
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && local),
        "HTTPS required outside loopback"
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.fragment().is_none()
            && url.query().is_none(),
        "URLs cannot include credentials, queries, or fragments"
    );
    Ok(url)
}

pub fn token(name: &str, prefix: &str) -> Result<String> {
    ensure!(
        name.starts_with(prefix)
            && name.ends_with("_TOKEN")
            && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
        "token variable name must match {prefix}*_TOKEN"
    );
    let value = env::var(name).with_context(|| format!("missing {name} in daemon environment"))?;
    ensure!(
        !value.is_empty() && value.bytes().all(|c| c.is_ascii_graphic()),
        "invalid bearer token in {name}"
    );
    Ok(value)
}

pub fn http_client(token_env: Option<&str>, prefix: &str) -> Result<Client> {
    let mut headers = HeaderMap::new();
    if let Some(name) = token_env {
        let mut bearer = HeaderValue::from_str(&format!("Bearer {}", token(name, prefix)?))?;
        bearer.set_sensitive(true);
        headers.insert(AUTHORIZATION, bearer);
    }
    Ok(Client::builder()
        .default_headers(headers)
        .redirect(redirect::Policy::none())
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .build()?)
}
