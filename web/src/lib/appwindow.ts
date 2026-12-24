// The app's window has the icon and the name in its title bar already, so the top bar leaves them out there (`in-app` in
// app.css). The app sets the flag before a page loads (`on_server` in crates/maacpfs-app/src/main.rs); a browser has none.

export const IN_APP = typeof window !== "undefined" && (window as any).MAACPFS_APP === true;

if (IN_APP) document.documentElement.classList.add("in-app");
