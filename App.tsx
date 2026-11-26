import { mount } from "nsh"
import { setupDesktopIntegrations } from "./src/desktop-integrations"
import { MainWindow } from "./src/main-window"

mount(() => <MainWindow />)
void setupDesktopIntegrations()
