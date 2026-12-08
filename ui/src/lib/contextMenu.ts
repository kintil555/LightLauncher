// Hides the webview's right-click menu, except where copy/paste is useful (same rule as Modrinth App's handleContextMenu).
const NON_TEXT = ["button", "checkbox", "radio", "submit", "reset", "file", "range", "color"];

export function hideContextMenu() {
  document.addEventListener("contextmenu", (event) => {
    const target = event.target;
    if (target instanceof Element) {
      if (target.closest('textarea, [contenteditable="true"]')) return;
      const input = target.closest("input");
      if (input && !NON_TEXT.includes(input.type)) return;
    }
    const selection = window.getSelection();
    if (target instanceof Node && selection && !selection.isCollapsed && selection.containsNode(target, true)) return;
    event.preventDefault();
  });
}
