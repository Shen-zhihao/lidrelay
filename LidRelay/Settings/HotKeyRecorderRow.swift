import KeyboardShortcuts
import SwiftUI

struct HotKeyRecorderRow: View {
    var body: some View {
        HStack {
            Text("全局快捷键")
            Spacer()
            KeyboardShortcuts.Recorder(for: .toggleCaffeine)
        }
    }
}
