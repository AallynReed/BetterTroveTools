document.addEventListener('modder_tools_loaded', () => {
    console.log("Modder Tools Vue initialized!");
    if (typeof Vue === 'undefined') {
        console.error("Vue.js failed to load!");
        return;
    }

    const { createApp, ref, onMounted } = Vue;

    const app = createApp({
        setup() {
            const { t } = window.ModderTools;
            // Only the Extract tab ships here; it runs entirely in the browser.
            const activeTab = ref('extract');
            const setActiveTab = (tabName) => {
                if (tabName === 'extract') activeTab.value = tabName;
            };

            onMounted(async () => {
                const url = 'views/modder_tools/extract.html';
                try {
                    // no-store: a default-cache fetch can return a stale 404,
                    // leaving the tab blank.
                    const response = await fetch(url, { cache: 'no-store' });
                    const el = document.getElementById('modder-extract-vue-app-inner');
                    if (response.ok && el) el.innerHTML = await response.text();
                } catch (e) {
                    console.error(`Failed to fetch ${url}:`, e);
                }
                document.dispatchEvent(new CustomEvent('modder_extract_loaded'));
            });

            return { t, activeTab, setActiveTab };
        }
    });

    if (window._modderToolsApp) window._modderToolsApp.unmount();
    window._modderToolsApp = app;
    app.mount('#modder-tools-vue-app');
});
