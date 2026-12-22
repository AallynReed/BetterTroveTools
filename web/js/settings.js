document.addEventListener('settings_loaded', async () => {
    console.log("Settings Vue initialized!");
    if (typeof Vue === 'undefined') {
        console.error("Vue.js failed to load!");
        return;
    }

    const { createApp, ref, reactive, onMounted } = Vue;

    const app = createApp({
        setup() {
            const t = (str, p) => window.I18nManager && window.I18nManager.t ? window.I18nManager.t(str, p) : str;
            const unwrap = (raw) => {
                if (raw && typeof raw === 'object' && raw.success !== undefined && raw.data && typeof raw.data === 'object') {
                    return raw.data;
                }
                return raw || {};
            };

            const activeTab = ref('general');
            
            const settings = reactive({
                accent_color: '#5ec6ff',
                app_font: 'system',
                ui_scale: 1,
                show_community_content: true,
                show_official_news: true,
                show_player_activity: true,
                hide_beta_features: false
            });

            const loadSettings = async () => {
                const data = window.AppSettings
                    ? await window.AppSettings.load(true)
                    : unwrap(await eel.get_settings()());
                if (data) {
                    settings.accent_color = data.accent_color || '#5ec6ff';
                    settings.app_font = data.app_font || 'system';
                    let scale = Number(data.ui_scale);
                    if (!isFinite(scale) || scale <= 0) scale = 1;
                    settings.ui_scale = Math.min(1.5, Math.max(0.7, scale));
                    settings.show_community_content = data.show_community_content !== false;
                    settings.show_official_news = data.show_official_news !== false;
                    settings.show_player_activity = data.show_player_activity !== false;
                    settings.hide_beta_features = data.hide_beta_features === true;
                }
            };

            // Shared with startup (main.js) so --accent-blue, --accent-rgb and the
            // derived --accent-ink can never drift apart between the two call sites.
            const applyAccentColor = (accentColor) => window.applyAccentColor(accentColor);

            const applyAppFont = (appFont) => {
                // Apply font globally
                const fontMap = {
                    'system': 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif',
                    'product-sans': '"Product Sans", system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif',
                    'noto-sans': '"Noto Sans", sans-serif',
                    'inter': 'Inter, sans-serif',
                    'roboto': 'Roboto, sans-serif',
                    'segoe-ui': '"Segoe UI", Tahoma, Geneva, Verdana, sans-serif',
                    'arial': 'Arial, Helvetica, sans-serif'
                };
                // Pull in the matching Google Fonts stylesheet if needed (no-op for
                // system / segoe-ui / arial / product-sans).
                if (window.ensureGoogleFont) window.ensureGoogleFont(appFont);
                document.documentElement.style.setProperty('--app-font', fontMap[appFont] || fontMap['system']);
            };

            const previewAccentColor = () => {
                applyAccentColor(settings.accent_color);
            };

            const saveGeneralSettings = async () => {
                applyAccentColor(settings.accent_color);
                applyAppFont(settings.app_font);
                
                const currentSettings = window.AppSettings
                    ? await window.AppSettings.load()
                    : unwrap(await eel.get_settings()());
                Object.assign(currentSettings, settings);
                
                const response = await eel.save_settings(currentSettings)();
                const response_data = unwrap(response);
                
                if (window.AppSettings) {
                    window.AppSettings._cache = { ...response_data };
                }
                
                document.dispatchEvent(new CustomEvent('app_settings_updated', {
                    detail: { settings: { ...response_data } }
                }));
            };

            const resetOnboardingTips = async () => {
                let confirmed = true;
                if (typeof window.showConfirmModal === 'function') {
                    confirmed = await window.showConfirmModal({
                        title: t('settings.reset_onboarding_tips'),
                        message: t('settings.show_tutorial_hint_chips_again_for_suppo_4aebcf'),
                        confirmLabel: t('settings.reset_tips'),
                        cancelLabel: t('common.cancel'),
                        danger: false
                    });
                }
                if (!confirmed) return;

                if (window.AppSettings) {
                    const settingsData = await window.AppSettings.load();
                    const prefs = settingsData.ui_preferences || {};
                    Object.keys(prefs).forEach((key) => {
                        if (key.startsWith('onboarding_') || key.startsWith('hint_')) {
                            delete prefs[key];
                        }
                    });
                    settingsData.ui_preferences = prefs;
                    await window.AppSettings.save();
                }
                window.showToast(t('settings.onboarding_tips_have_been_reset_they_wil_dbc086'));
            };

            onMounted(async () => {
                await loadSettings();
            });

            return {
                t, activeTab, settings, previewAccentColor, saveGeneralSettings,
                resetOnboardingTips
            };
        }
    });

    if (window.CustomVueSelect) app.component('custom-vue-select', window.CustomVueSelect);
    if (window._settingsApp) window._settingsApp.unmount();
    window._settingsApp = app;
    app.mount('#settings-vue-app');
});
