// The tutorials' copy buttons: each holds its commands in data-commands, and says through a live
// region whether they reached the clipboard.
(function () {
    var status = document.createElement("div");
    status.className = "visually-hidden";
    status.setAttribute("role", "status");
    status.setAttribute("aria-live", "polite");
    document.body.appendChild(status);

    function say(text) {
        // Emptied first, so the same words twice are spoken twice.
        status.textContent = "";
        setTimeout(function () { status.textContent = text; }, 50);
    }

    function fallback(text) {
        var area = document.createElement("textarea");
        area.value = text;
        area.setAttribute("readonly", "");
        area.className = "visually-hidden";
        document.body.appendChild(area);
        area.select();
        var copied = false;
        try { copied = document.execCommand("copy"); } catch (e) { copied = false; }
        document.body.removeChild(area);
        return copied;
    }

    document.addEventListener("click", function (event) {
        var button = event.target.closest("button.copy-commands");
        if (!button) return;
        var text = button.getAttribute("data-commands");
        if (navigator.clipboard && window.isSecureContext) {
            navigator.clipboard.writeText(text).then(
                function () { say("Copied."); },
                function () { say(fallback(text) ? "Copied." : "Could not copy."); }
            );
        } else {
            say(fallback(text) ? "Copied." : "Could not copy.");
        }
    });
})();
