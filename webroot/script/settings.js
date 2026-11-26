// Settings page behavior, loaded as an external script so a strict
// Content-Security-Policy can block inline scripts and event handlers.

document.addEventListener("DOMContentLoaded", () => {
    const balanceTracker = new BalanceTracker();
    const triggers = new TriggerQueue();

    new HelipadWebsocket((event, args) => {
        console.log("WebSocket event:", event, args);
        if (event == "balance") {
            balanceTracker.setBalance(args[0]);
        }
        else if (event == "payment" || event == "boost" || event == "stream") {
            if (args[0] && args[0].effects) {
                triggers.handleTriggers(args[0].effects);
            }
        }
    });

    const now = new Date();
    const oneMonthAgo = new Date(now.getFullYear(), now.getMonth() - 1, now.getDate());

    const formatDate = (date) => {
        const day = date.getDate().toString().padStart(2, '0');
        const month = (date.getMonth() + 1).toString().padStart(2, '0');
        const year = date.getFullYear().toString();
        return year + '-' + month + '-' + day;
    };

    const startDate = document.querySelector("#export-start-date");
    const endDate = document.querySelector("#export-end-date");
    const exportForm = document.querySelector("#export-form");
    if (startDate && endDate && exportForm) {
        startDate.value = formatDate(oneMonthAgo);
        endDate.value = formatDate(now);

        exportForm.addEventListener("submit", () => {
            const start = document.querySelector("#export-start-date").value + " 00:00:00";
            const end = document.querySelector("#export-end-date").value + " 23:59:59";

            document.querySelector("#export-start-date-ts").value = Math.floor(new Date(start).getTime() / 1000);
            document.querySelector("#export-end-date-ts").value = Math.floor(new Date(end).getTime() / 1000);
        });
    }
});

document.addEventListener("click", (ev) => {
    const playLink = ev.target.closest("[data-play-sound]");
    if (playLink) {
        ev.preventDefault();
        const soundFile = playLink.getAttribute("data-play-sound");
        if (soundFile) {
            new SoundPew().play({ sound_file: soundFile }).catch(() => {});
        }
        return;
    }

    const replaceBtn = ev.target.closest("[data-replace-file]");
    if (!replaceBtn) return;

    const show = document.querySelector(replaceBtn.getAttribute("data-replace-file"));
    if (show) {
        show.classList.remove("d-none");
        show.style.display = "";
    }

    const removeSel = replaceBtn.getAttribute("data-remove");
    const removeEl = removeSel ? document.querySelector(removeSel) : null;
    if (removeEl) removeEl.remove();
});

function requestElement(event) {
    return (event.detail && event.detail.elt) || event.target;
}

function responseText(event) {
    const xhr = event.detail && event.detail.xhr;
    return xhr && typeof xhr.responseText === "string" ? xhr.responseText : "";
}

function responseStatus(event) {
    const xhr = event.detail && event.detail.xhr;
    return xhr ? xhr.status : 0;
}

// Alerts are read here, before htmx swaps, because a successful response can
// remove the button that carries data-success-alert. The alert itself is
// deferred so the swapped markup is on screen first.
htmx.on("htmx:beforeOnLoad", (event) => {
    const elt = requestElement(event);
    if (!elt || !elt.hasAttribute) return;
    if (!elt.hasAttribute("data-success-alert") && !elt.hasAttribute("data-failure-alert")) return;

    const status = responseStatus(event);
    const text = responseText(event);
    if (status === 200 && elt.hasAttribute("data-success-alert")) {
        const message = elt.getAttribute("data-success-alert");
        setTimeout(() => alert(message), 0);
    } else if (status !== 200 && elt.hasAttribute("data-failure-alert")) {
        const message = elt.getAttribute("data-failure-alert") + text;
        setTimeout(() => alert(message), 0);
    }
});

htmx.on("htmx:sendError", (event) => {
    const elt = requestElement(event);
    if (elt && elt.hasAttribute && elt.hasAttribute("data-failure-alert")) {
        alert(elt.getAttribute("data-failure-alert") + responseText(event));
        return;
    }
    alert("Unable to contact Helipad");
});

htmx.on("htmx:responseError", (event) => {
    const elt = requestElement(event);
    const text = responseText(event);
    if (elt && elt.hasAttribute && elt.hasAttribute("data-error-toast")) {
        showToast(elt.getAttribute("data-error-toast") + text, "error");
        return;
    }
    if (elt && elt.hasAttribute && (elt.hasAttribute("data-failure-alert") || elt.hasAttribute("data-success-alert"))) {
        return;
    }
    const error = (event.detail && event.detail.error) || "";
    alert(error + "\n" + text);
});

htmx.on("htmx:afterRequest", (event) => {
    const elt = requestElement(event);
    if (!elt || !elt.hasAttribute || !elt.hasAttribute("data-close-modal")) return;
    if (responseStatus(event) !== 200) return;

    const modal = elt.closest(".modal");
    if (modal) $(modal).modal("hide");
    if (elt.hasAttribute("data-scroll-top")) {
        $(".inbox_msg").prop("scrollTop", 0);
    }
});

function initOnce(root, selector, fn) {
    if (!root || root.nodeType !== 1) return;

    const matches = [];
    if (root.matches(selector)) matches.push(root);
    if (root.querySelectorAll) {
        root.querySelectorAll(selector).forEach(node => matches.push(node));
    }

    matches.forEach(node => {
        if (node.dataset.settingsInit === "1") return;
        node.dataset.settingsInit = "1";
        fn(node);
    });
}

function initGeneralSettings(form) {
    const fetchMetadata = form.querySelector("#fetch-metadata");
    const whitelist = form.querySelector("#metadata-whitelist-group");
    if (fetchMetadata && whitelist) {
        fetchMetadata.addEventListener("change", ev => {
            whitelist.classList.toggle("d-none", !ev.target.checked);
        });
    }

    const hideBoosts = form.querySelector("#hide-boosts");
    const hideBelow = form.querySelector("#hide-boosts-below");
    if (hideBoosts && hideBelow) {
        hideBoosts.addEventListener("change", ev => {
            hideBelow.required = ev.target.checked;
            hideBelow.value = ev.target.checked ? hideBelow.value : "";
        });
        hideBelow.addEventListener("keyup", ev => {
            hideBoosts.checked = ev.target.value != "";
        });
    }

    const pewFile = form.querySelector("#custom-pew-file");
    const customPew = form.querySelector("#custom-pew");
    if (pewFile && customPew) {
        pewFile.addEventListener("change", () => {
            customPew.checked = true;
        });
    }

    if (form.hasAttribute("data-saved")) {
        const saveBtn = form.querySelector("#save-btn");
        setTimeout(() => {
            if (saveBtn) saveBtn.innerHTML = "Save Settings";
        }, 3000);
    }
}

function initSortable(items) {
    new Sortable(items, {
        handle: ".sort-handle",
        animation: 150,
        onSort: function (ev) {
            ev.item.setAttribute("hx-vals", JSON.stringify({
                position: ev.newIndex + 1
            }));

            ev.item.dispatchEvent(new CustomEvent("move", ev));
        },
    });
}

function initTriggerList(items) {
    initSortable(items);

    items.querySelectorAll(".webhook-status[data-webhook-ts]").forEach(el => {
        const ts = parseInt(el.getAttribute("data-webhook-ts"), 10);
        if (!isNaN(ts)) {
            el.title = `Last request: ${new Date(ts * 1000).toLocaleString()}`;
        }
    });
}

function initTriggerEdit(form) {
    form.querySelectorAll("button[data-show]").forEach(btn => {
        btn.addEventListener("click", function () {
            const section = document.getElementById(this.dataset.show);
            if (!section) return;
            section.style.display = "block";
            this.style.display = "none";
        });
    });

    form.querySelectorAll("button[data-hide]").forEach(btn => {
        btn.addEventListener("click", function () {
            const targetId = this.dataset.hide;
            const section = document.getElementById(targetId);
            const showBtn = form.querySelector('[data-show="' + targetId + '"]');
            if (!section) return;

            section.querySelectorAll('input:not([type="hidden"]), select').forEach(input => {
                input.value = "";
            });

            section.querySelectorAll(".existing-item").forEach(item => {
                item.parentNode.removeChild(item);
            });

            section.querySelectorAll(".new-item").forEach(item => {
                item.style.display = "";
            });

            section.style.display = "none";
            if (showBtn) showBtn.style.display = "";
        });
    });
}

function initNumerologyEdit(form) {
    form.querySelectorAll("#emoji-picker span").forEach(btn => btn.addEventListener("click", () => {
        const input = form.querySelector("#num-emoji");
        if (input) input.value = input.value + btn.innerHTML;
    }));

    const pickerBtn = form.querySelector("#emoji-picker-btn");
    const picker = form.querySelector("#emoji-picker");
    if (pickerBtn && picker) {
        pickerBtn.addEventListener("click", () => {
            picker.classList.toggle("d-none");
        });
    }
}

function initWebhookEdit(form) {
    const amount = form.querySelector("#edit-wh-amount");
    const equality = form.querySelector("#edit-wh-equality");
    if (!amount || !equality) return;

    const sync = () => {
        amount.style.display = equality.value === "" ? "none" : "";
    };
    sync();
    equality.addEventListener("change", sync);
}

htmx.onLoad((el) => {
    initOnce(el, "#general-settings-form", initGeneralSettings);
    initOnce(el, "#trigger-items", initTriggerList);
    initOnce(el, "#numerology-items", initSortable);
    initOnce(el, "#trigger-edit-form", initTriggerEdit);
    initOnce(el, "#numerology-edit-form", initNumerologyEdit);
    initOnce(el, "#webhook-edit-form", initWebhookEdit);
});
