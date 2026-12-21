// Shared state + helpers for the Modder Tools split.
// MUST load before index.js and extract.js. Idempotent so re-loads
// (e.g. a view re-entry) never clobber the live reactive store.
(function () {
    if (window.ModderTools) return;
    if (typeof Vue === 'undefined') {
        console.error("Vue.js failed to load before ModderTools shared!");
        return;
    }

    const { reactive } = Vue;

    const t = (str, p) => window.I18nManager && window.I18nManager.t ? window.I18nManager.t(str, p) : str;

    // A module-level Vue.reactive is shared across every createApp instance and
    // stays reactive in each. RULE: mutate `store.x`, never reassign `store`.
    const store = reactive({
        isWorking: {
            extracting: false
        }
    });

    window.ModderTools = {
        store,
        t
    };
})();
