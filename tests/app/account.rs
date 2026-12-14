use super::{Action, Message, Operation, Setup, authorize};
use crate::plugins::providers::{Call, MusicProvider, ProviderCapabilities, ProviderRegistry};

struct TestProvider;

impl MusicProvider for TestProvider {
    fn id(&self) -> &'static str {
        "test"
    }

    fn name(&self) -> &'static str {
        "Test"
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            account: true,
            login_configured: true,
            ..Default::default()
        }
    }

    fn login(
        &self,
        id: String,
        secret: String,
        _cancel: tokio::sync::oneshot::Receiver<()>,
    ) -> Call<'_, ()> {
        Box::pin(async move {
            assert!(id.is_empty() && secret.is_empty());
            Ok(())
        })
    }
}

#[tokio::test]
async fn configured_build_starts_the_provider_login_without_a_file_dialog() {
    let mut providers = ProviderRegistry::default();
    providers.register(TestProvider).unwrap();
    let (_cancel, listener) = tokio::sync::oneshot::channel();
    let result = authorize(providers, "test", Operation::Login, None, listener).await;
    assert_eq!(result, Ok((true, None)));
}

#[test]
fn setup_drops_the_secret_on_submit_or_collapse_and_never_logs_it() {
    let mut setup = Setup {
        open: true,
        client_id: " example ".into(),
        client_secret: "test-secret".into(),
    };
    let message = Message::Account(Action::ClientSecret(setup.client_secret.clone()));
    assert!(!format!("{message:?}").contains("test-secret"));
    let (id, secret) = setup.submit().unwrap();
    assert_eq!(id, "example");
    assert!(secret == "test-secret");
    assert!(setup.client_secret.is_empty());
    setup.client_secret = "test-secret".into();
    setup.toggle();
    assert!(setup.client_secret.is_empty());
    assert!(setup.submit().is_none());
    assert_eq!(setup.client_id, "example");
}
