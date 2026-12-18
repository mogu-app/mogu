use super::*;
use std::sync::Arc;

impl MonthView {
    fn opener(&self) -> fn(&str) -> bool {
        #[cfg(test)]
        return self.grid.opener.unwrap_or(|_| true);
        #[cfg(not(test))]
        {
            #[cfg(debug_assertions)]
            if self.demo {
                return |_| true;
            }
            |url| mogu_platform::open_issue(url).is_ok()
        }
    }

    pub(super) fn open_source(&mut self, cx: &mut Context<Self>) {
        let launch = self.opener();
        let Some(panel) = &mut self.grid.panel else {
            return;
        };
        if panel.opening.is_some() {
            return;
        }
        let Some(issue) = panel
            .detail
            .as_deref()
            .and_then(|id| self.board.visible_issue(id))
        else {
            return;
        };
        let url = issue.url.clone();
        let identifier = issue.identifier.clone();
        let mut parts = url
            .strip_prefix("https://linear.app/")
            .unwrap_or_default()
            .split('/');
        if parts.next().is_none_or(str::is_empty)
            || parts.next() != Some("issue")
            || parts.next() != Some(identifier.as_str())
        {
            panel.failed = true;
            cx.notify();
            return;
        }
        let epoch = self.board.epoch();
        let token = Arc::new(());
        panel.opening = Some(token.clone());
        panel.failed = false;
        cx.notify();
        let pending = cx.background_spawn(async move { (launch(&url), url) });
        cx.spawn(async move |view, cx| {
            let (ok, url) = pending.await;
            let _ = view.update(cx, |view, cx| {
                let Some(panel) = &mut view.grid.panel else {
                    return;
                };
                if view.board.epoch() != epoch
                    || !panel
                        .opening
                        .as_ref()
                        .is_some_and(|t| Arc::ptr_eq(t, &token))
                {
                    return;
                }
                panel.opening = None;
                panel.failed = !ok
                    && panel
                        .detail
                        .as_deref()
                        .and_then(|id| view.board.visible_issue(id))
                        .is_some_and(|i| i.url == url && i.identifier == identifier);
                cx.notify();
            });
        })
        .detach();
    }
}
