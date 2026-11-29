// ---- The module list: collapsed content, alerts, and the dashboard pages (sorted by DashboardOrder) ----
IModule* AlertsModuleInstance();  // topbar/alerts/alerts.inc
IModule* TransfersModuleInstance();  // topbar/bar/transfers.inc: PCTracker phone <-> PC transfers
IModule* PhoneModuleInstance();  // topbar/bar/phone.inc: the phone page and the collapsed indicator
IModule* const g_modules[] = {&g_clockModule, &g_mediaModule, AlertsModuleInstance(), &g_idlePage, PhoneModuleInstance(), &g_hardwarePage, &g_shelf, TransfersModuleInstance()};
