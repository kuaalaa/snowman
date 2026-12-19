import { Island } from './features/Island'
import { createRoot } from 'react-dom/client'
import App from './App'
import './styles/main.css'

createRoot(document.getElementById('root')!).render(window.location.hash === '#island' ? <Island /> : <App />)
