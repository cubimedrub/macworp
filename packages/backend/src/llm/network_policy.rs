//! Which networks the backend may reach for an LLM server a web user named.
//!
//! A user's own OpenAI-compatible server (Ollama, llama.cpp, vLLM) is an address the user typed,
//! so without a check the backend could be made to probe its own network or a cloud metadata
//! service (server side request forgery). The administrator lists the networks that must not be
//! reached (`llm.blocked_networks`, CIDR notation); everything else, including private networks
//! that hold a local model, stays reachable. The check is made twice: when the provider is
//! saved, and on every connection through a resolver of the HTTP client, so a name that later
//! points somewhere else (DNS rebinding) and a redirect are caught too. Addresses of the
//! administrator's own provider and of the desktop user's list are trusted and not checked.

use std::{
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use ipnet::IpNet;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

use super::Error;

/// Networks blocked when the administrator sets nothing: this host (loopback, `0.0.0.0`) and the
/// link-local ranges where cloud providers answer with credentials and instance data.
pub const DEFAULT_BLOCKED_NETWORKS: [&str; 6] = [
    "127.0.0.0/8",
    "::1/128",
    "0.0.0.0/8",
    "169.254.0.0/16",
    "fe80::/10",
    "fd00:ec2::254/128",
];

/// Seconds the connection to a user's server may take to be established.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Seconds without any data before a request to a user's server is given up.
const READ_TIMEOUT: Duration = Duration::from_secs(300);
/// Seconds one whole request to a user's server may take.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(900);

/// The networks the backend must not reach for a user's own server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkPolicy {
    /// Blocked networks
    blocked: Vec<IpNet>,
}

impl NetworkPolicy {
    /// Creates the policy from CIDR strings.
    ///
    /// # Arguments
    /// * `networks` - blocked networks such as `10.0.0.0/8`; a bare address counts as one host
    ///
    /// # Errors
    /// [`Error::NotConfigured`] naming the entry that is not a network.
    pub fn parse<S: AsRef<str>>(networks: &[S]) -> Result<Self, Error> {
        let mut blocked = Vec::with_capacity(networks.len());
        for entry in networks {
            let entry = entry.as_ref().trim();
            let network = entry
                .parse::<IpNet>()
                .or_else(|_| entry.parse::<IpAddr>().map(IpNet::from))
                .map_err(|_| {
                    Error::NotConfigured(format!(
                        "llm.blocked_networks: `{entry}` is not a network like 10.0.0.0/8"
                    ))
                })?;
            blocked.push(network);
        }
        Ok(Self { blocked })
    }

    /// Whether the backend may connect to an address. An IPv4 address written as IPv6
    /// (`::ffff:10.0.0.1`) is judged as the IPv4 address.
    ///
    /// # Arguments
    /// * `address` - the address to check
    pub fn allows(&self, address: IpAddr) -> bool {
        let address = address.to_canonical();
        !self
            .blocked
            .iter()
            .any(|network| network.contains(&address))
    }

    /// Checks a base URL before it is stored: scheme, no credentials in it, and every address
    /// its host resolves to.
    ///
    /// # Arguments
    /// * `url` - the base URL the user typed
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when the URL is unusable, the host does not resolve, or one of its
    /// addresses is in a blocked network.
    pub async fn verify(&self, url: &str) -> Result<(), Error> {
        let parsed = reqwest::Url::parse(url)
            .map_err(|_| Error::NotConfigured("the base URL is not valid".to_string()))?;
        if !parsed.username().is_empty() || parsed.password().is_some() {
            return Err(Error::NotConfigured(
                "the base URL must not contain a user name or password, use the API key field"
                    .to_string(),
            ));
        }
        self.check_address(url)?;
        let host = parsed
            .host_str()
            .ok_or_else(|| Error::NotConfigured("the base URL has no host".to_string()))?;
        let port = parsed.port_or_known_default().unwrap_or(80);
        let addresses: Vec<SocketAddr> = match host
            .trim_matches(|c| c == '[' || c == ']')
            .parse::<IpAddr>()
        {
            Ok(address) => vec![SocketAddr::new(address, port)],
            Err(_) => tokio::net::lookup_host((host, port))
                .await
                .map_err(|_| {
                    Error::NotConfigured("the host of the base URL cannot be found".to_string())
                })?
                .collect(),
        };
        if addresses.is_empty() {
            return Err(Error::NotConfigured(
                "the host of the base URL cannot be found".to_string(),
            ));
        }
        if addresses.iter().any(|address| !self.allows(address.ip())) {
            return Err(Error::NotConfigured(
                "the base URL points into a network the administrator has blocked".to_string(),
            ));
        }
        Ok(())
    }

    /// Refuses a base URL whose host is an address (not a name) in a blocked network. A name is
    /// checked by the client's resolver when it connects; an address in the URL never reaches
    /// the resolver, so it has to be checked here before every use.
    ///
    /// # Arguments
    /// * `url` - the base URL of the user's server
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when the URL is unusable or its address is blocked.
    pub fn check_address(&self, url: &str) -> Result<(), Error> {
        let parsed = reqwest::Url::parse(url)
            .map_err(|_| Error::NotConfigured("the base URL is not valid".to_string()))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| Error::NotConfigured("the base URL has no host".to_string()))?;
        match host
            .trim_matches(|c| c == '[' || c == ']')
            .parse::<IpAddr>()
        {
            Ok(address) if !self.allows(address) => Err(Error::NotConfigured(
                "the base URL points into a network the administrator has blocked".to_string(),
            )),
            _ => Ok(()),
        }
    }

    /// An HTTP client that only connects to allowed addresses: its resolver drops blocked
    /// addresses (and fails when none is left), an address written into the URL is refused when
    /// it is blocked, redirects are not followed and no proxy is used (a proxy would resolve the
    /// name itself).
    pub fn client(&self) -> Result<reqwest::Client, Error> {
        let policy = Arc::new(self.clone());
        reqwest::Client::builder()
            .dns_resolver(Arc::new(GuardedResolver {
                policy: policy.clone(),
            }))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .timeout(TOTAL_TIMEOUT)
            .build()
            .map_err(|_| Error::NotConfigured("the HTTP client cannot be built".to_string()))
    }
}

/// Resolves names like the system does, then removes the addresses of blocked networks.
struct GuardedResolver {
    /// The policy to apply
    policy: Arc<NetworkPolicy>,
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let policy = self.policy.clone();
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let allowed: Vec<SocketAddr> = found
                .filter(|address| policy.allows(address.ip()))
                .collect();
            if allowed.is_empty() {
                return Err("the address is in a blocked network".into());
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The policy the defaults make.
    fn default_policy() -> NetworkPolicy {
        NetworkPolicy::parse(&DEFAULT_BLOCKED_NETWORKS).unwrap()
    }

    /// Entries are networks or single addresses; anything else names the entry.
    #[test]
    fn parses_networks_and_addresses() {
        assert!(NetworkPolicy::parse(&["10.0.0.0/8", "192.168.1.5", "fd00::/8"]).is_ok());
        let error = NetworkPolicy::parse(&["10.0.0.0/8", "lan"]).unwrap_err();
        assert!(error.to_string().contains("`lan`"), "{error}");
        assert!(NetworkPolicy::parse(&["10.0.0.0/33"]).is_err());
    }

    /// Loopback and the metadata range are blocked by default, private networks are not, and an
    /// IPv4 address in IPv6 clothes is judged as IPv4.
    #[test]
    fn defaults_block_this_host_and_metadata() {
        let policy = default_policy();
        for blocked in [
            "127.0.0.1",
            "127.5.5.5",
            "::1",
            "0.0.0.0",
            "169.254.169.254",
            "fe80::1",
            "fd00:ec2::254",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
        ] {
            assert!(!policy.allows(blocked.parse().unwrap()), "{blocked}");
        }
        for allowed in [
            "10.1.2.3",
            "192.168.0.10",
            "172.16.0.1",
            "93.184.216.34",
            "fd12::1",
        ] {
            assert!(policy.allows(allowed.parse().unwrap()), "{allowed}");
        }
    }

    /// An administrator's list replaces the defaults: it can block a private network and allow
    /// loopback again.
    #[test]
    fn own_list_replaces_the_defaults() {
        let policy = NetworkPolicy::parse(&["10.0.0.0/8"]).unwrap();
        assert!(!policy.allows("10.9.9.9".parse().unwrap()));
        assert!(policy.allows("127.0.0.1".parse().unwrap()));
        assert!(policy.allows("169.254.169.254".parse().unwrap()));
    }

    /// `verify` refuses blocked literals, URLs with credentials and unusable URLs; it accepts an
    /// address outside the blocked networks without any lookup.
    #[tokio::test]
    async fn verify_checks_urls() {
        let policy = default_policy();
        for blocked in [
            "http://127.0.0.1:11434",
            "http://[::1]:8080/v1/",
            "http://169.254.169.254/latest/",
            "http://[::ffff:127.0.0.1]/",
        ] {
            let error = policy.verify(blocked).await.unwrap_err();
            assert!(error.to_string().contains("blocked"), "{blocked}: {error}");
        }
        assert!(policy.verify("http://user:pw@10.0.0.5/").await.is_err());
        assert!(policy.verify("not a url").await.is_err());
        assert!(policy.verify("http://10.0.0.5:11434").await.is_ok());
        assert!(policy.verify("https://192.168.1.20/v1/").await.is_ok());
    }

    /// A name that resolves to loopback is refused (`localhost` resolves to it everywhere).
    #[tokio::test]
    async fn verify_checks_resolved_names() {
        let error = default_policy()
            .verify("http://localhost:11434")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("blocked"), "{error}");
    }

    /// The client's resolver refuses a name that resolves only to blocked addresses, so a
    /// request cannot reach loopback through a name, and does not follow redirects.
    #[tokio::test]
    async fn client_refuses_blocked_names() {
        let client = default_policy().client().unwrap();
        let result = client.get("http://localhost:9/").send().await;
        assert!(result.is_err(), "the connection must not be made");
    }
}
