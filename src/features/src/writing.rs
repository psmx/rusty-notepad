//! No provider or transport ships with the editor. A host may supply an
//! authorized provider after recording explicit consent for the current use.
use crate::{contracts::*, lines::*};

pub trait AiProvider: Send + Sync {
    fn id(&self) -> &str;
    fn request(&self, text: &str, token: &CancellationToken) -> EditorResult<String>;
}

#[derive(Default)]
pub struct WritingTools<'a> {
    pub provider: Option<&'a dyn AiProvider>,
    pub consented_provider: Option<&'a str>,
    pub online: bool,
}
impl WritingTools<'_> {
    pub fn request(
        &self,
        settings: &PrivacySettings,
        text: &str,
        token: &CancellationToken,
    ) -> EditorResult<String> {
        poll(token)?;
        let unavailable = || err(ErrorKind::NetworkDisabledOrOffline);
        let provider = self.provider.ok_or_else(unavailable)?;
        if !settings.external_ai_services_enabled
            || !self.online
            || provider.id().is_empty()
            || self.consented_provider != Some(provider.id())
        {
            return Err(unavailable());
        }
        let answer = provider.request(text, token);
        poll(token)?;
        answer
    }
}
