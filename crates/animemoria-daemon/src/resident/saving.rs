use animemoria_core::CaptureKind;

use super::Resident;

impl Resident {
    pub(super) fn saving_started(&mut self, kind: CaptureKind) {
        self.saving.push(kind);
        self.show_saving(kind);
    }

    pub(super) fn saving_ended(&mut self, kind: CaptureKind, written: bool) {
        if let Some(index) = self.saving.iter().position(|pending| *pending == kind) {
            self.saving.remove(index);
        }
        if let Some(&pending) = self.saving.last() {
            return self.show_saving(pending);
        }
        self.shell.osd.hide();
        if written {
            self.shell.osd.show("保存しました");
        }
    }

    fn show_saving(&self, kind: CaptureKind) {
        let text = match kind {
            CaptureKind::Recording => "録画を保存中",
            _ => "リプレイを保存中",
        };
        self.shell.osd.busy(text);
    }
}
