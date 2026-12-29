//! Empty Trash: what the server must keep, and the store after the server deleted the rest. The
//! deletion itself never waits in the queue (`MailSource::empty_trash`).

use hyperbox_core::contract::model::{AccountId, FolderId, FolderRole, MailBackend};
use hyperbox_core::contract::{Error, Result};

use crate::db::State;

pub struct Plan {
    trash: FolderId,
    /// Gmail's labels: a trashed Message with other labels is still only in the Trash.
    labels_go: bool,
    /// The Messages in the Trash here with no change on its way: the server deletes them.
    pub gone: Vec<String>,
    /// The Messages with a change on its way that are not in the Trash here. The server may
    /// still have one there.
    pub keep: Vec<String>,
}

pub fn plan(s: &State, account: AccountId) -> Result<Plan> {
    let trash = s
        .store
        .folders(account)?
        .into_iter()
        .find(|f| f.role == Some(FolderRole::Trash))
        .ok_or_else(|| Error::Rejected("This account has no Trash folder.".into()))?;
    // The server moved a Message and did not name its new id: it could not be kept by its id.
    if !s.queue.markers(account)?.is_empty() {
        return Err(Error::Rejected(
            "Hyperbox is still moving mail in this account. Try again in a moment.".into(),
        ));
    }
    let pending = s.queue.pending(account)?;
    let mut keep = Vec::new();
    for remote_id in &pending {
        let state = s.store.message_state(account, remote_id)?;
        if !state.is_some_and(|(_, folders)| folders.contains(&trash.id)) {
            keep.push(remote_id.clone());
        }
    }
    let mut gone = s.store.folder_head(account, &trash.remote_id, u32::MAX)?;
    gone.retain(|id| !pending.contains(id));
    let record = crate::local::account(s.store.as_ref(), account)?;
    Ok(Plan {
        trash: trash.id,
        labels_go: record.semantics.labels
            && matches!(
                record.mail.backend,
                MailBackend::GmailRest | MailBackend::Imap(_)
            ),
        gone,
        keep,
    })
}

/// The server deleted these Messages of [`Plan::gone`]. One that is in another Folder too only
/// leaves the Trash; one that the person took out of the Trash meanwhile is left to the sync.
pub fn settle(s: &mut State, account: AccountId, plan: &Plan, ids: &[String]) -> Result<()> {
    for remote_id in ids {
        let Some((_, mut folders)) = s.store.message_state(account, remote_id)? else {
            continue;
        };
        if !folders.contains(&plan.trash) {
            continue;
        }
        folders.retain(|f| *f != plan.trash);
        if folders.is_empty() || plan.labels_go {
            s.store.delete_message(account, remote_id)?;
        } else {
            s.store.set_message_folders(account, remote_id, &folders)?;
        }
    }
    Ok(())
}
