import { createApp } from 'vue'
import naive from 'naive-ui'
import AppRoot from './AppRoot.vue'
import ControllerRoot from './ControllerRoot.vue'
import './styles.css'

const isController = new URLSearchParams(window.location.search).get('controller') === '1'
createApp(isController ? ControllerRoot : AppRoot).use(naive).mount('#app')
