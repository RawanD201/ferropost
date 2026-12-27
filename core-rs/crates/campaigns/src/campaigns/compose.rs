//! One campaign message for one recipient.

use std::sync::Arc;

use ferropost_domain::campaigns::Task;
use ferropost_domain::send_api::Attachment;
use ferropost_sender::smtp::{Outgoing, message_id};
use ferropost_sender::template::TaskInfo;

use crate::compose::{ContactData, Links, Mail};

pub struct Composer<'a> {
    pub task: &'a Task,
    /// The mailbox this mail is from.
    pub sender: &'a str,
    pub attachments: &'a Arc<[Attachment]>,
    /// The template prepared for the campaign (unsubscribe link added).
    pub content: &'a str,
    pub links: Links<'a>,
}

impl Composer<'_> {
    pub fn compose(
        &self,
        recipient: &str,
        contact: Option<&ContactData>,
        rng: &mut impl rand::Rng,
    ) -> Outgoing {
        let t = self.task;
        let mail = Mail {
            recipient,
            contact,
            sender: self.sender,
            sender_name: &t.full_name,
            subject: &t.subject,
            content: self.content,
            reply_to: &t.reply_to,
            attachments: self.attachments,
            message_id: message_id(self.sender),
            template_id: t.template_id,
            task_id: t.id,
            campaign_id: t.id.into(),
            group_id: t.group_id,
            unsubscribe: t.unsubscribe == 1,
            track_click: t.track_click == 1,
            track_open: t.track_open == 1,
            task: Some(task_info(t, self.sender)),
            api: Default::default(),
        };
        mail.compose(&self.links, rng)
    }
}

fn task_info(t: &Task, sender: &str) -> TaskInfo {
    TaskInfo {
        id: t.id.into(),
        task_name: t.task_name.clone(),
        addresser: sender.to_owned(),
        subject: t.subject.clone(),
        full_name: t.full_name.clone(),
        recipient_count: t.recipient_count.into(),
        task_process: t.task_process.into(),
        pause: t.pause.into(),
        template_id: t.template_id.into(),
        is_record: t.is_record.into(),
        unsubscribe: t.unsubscribe.into(),
        threads: t.threads.into(),
        track_open: t.track_open.into(),
        track_click: t.track_click.into(),
        start_time: t.start_time.into(),
        create_time: t.create_time.into(),
        update_time: t.update_time.into(),
        remark: t.remark.clone(),
        active: t.active.into(),
    }
}
