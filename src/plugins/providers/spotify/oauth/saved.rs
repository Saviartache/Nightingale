use super::{Client, Error, INVALID, Marks, Token, renew};
use crate::storage::AccountGrant;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

#[derive(Default)]
pub(super) struct State {
    grant: Option<AccountGrant>,
    playback: Option<Zeroizing<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Saved<'a> {
    client_id: &'a str,
    catalog: &'a str,
    playback: Option<&'a str>,
    #[serde(default)]
    pub(super) marks: Marks,
}

impl Drop for Token {
    fn drop(&mut self) {
        self.access.zeroize();
        self.refresh.zeroize();
    }
}

impl Token {
    pub(in super::super) fn remember_player(&mut self, player: &mut Token) {
        self.saved.playback = Some(Zeroizing::new(std::mem::take(&mut player.refresh)));
    }

    pub(in super::super) async fn save(&mut self, grant: AccountGrant) -> Result<(), String> {
        let saved = Saved {
            client_id: &self.client_id,
            catalog: &self.refresh,
            playback: self.saved.playback.as_ref().map(|s| s.as_str()),
            marks: self.marks,
        };
        let bytes = Zeroizing::new(serde_json::to_vec(&saved).map_err(|_| INVALID)?);
        grant.save(bytes).await?;
        self.saved.grant = Some(grant);
        Ok(())
    }

    pub(super) async fn replace(&mut self, mut fresh: Self) -> Result<(), String> {
        let changed = fresh.refresh != self.refresh;
        fresh.saved = std::mem::take(&mut self.saved);
        *self = fresh;
        if changed {
            self.save_again().await?;
        }
        Ok(())
    }

    pub(super) async fn save_again(&mut self) -> Result<(), String> {
        match self.saved.grant.clone() {
            Some(grant) => self.save(grant).await,
            None => Ok(()),
        }
    }

    pub(in super::super) async fn restore(
        client: &Client,
        grant: &AccountGrant,
        player_id: &str,
    ) -> Result<(Self, Option<Self>), Error> {
        let bytes = grant.load().await?;
        let info: Saved<'_> = serde_json::from_slice(&bytes).map_err(|_| Error::Revoked)?;
        let valid =
            |s: &str| (1..=8192).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_graphic());
        if info.client_id.len() != 32
            || !info.client_id.bytes().all(|b| b.is_ascii_hexdigit())
            || (info.client_id != player_id) != info.playback.is_some()
            || !valid(info.catalog)
            || info.playback.is_some_and(|s| !valid(s))
        {
            return Err(Error::Revoked);
        }
        let mut token = renew(client, info.client_id, info.catalog).await?;
        token.marks = info.marks;
        let player = match info.playback {
            Some(refresh) => Some(renew(client, player_id, refresh).await?),
            None => None,
        };
        Ok((token, player))
    }
}
