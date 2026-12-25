import { createApp } from 'vue'
import i18n from '@/i18n'
import pinia from '@/store'
import router from '@/router'
import App from '@/App.vue'
import { setAppContext } from '@/config/appContext'

import '@fontsource-variable/ibm-plex-sans/wght.css'
import '@fontsource/ibm-plex-mono/400.css'
import '@fontsource/ibm-plex-mono/500.css'
import '@unocss/reset/normalize.css'
import '@/styles/uno.css'
import '@/styles/index.scss'

const app = createApp(App)

app.use(i18n)
app.use(pinia)
app.use(router)
setAppContext(app._context)
app.mount('#root')
