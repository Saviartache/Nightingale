const root = document.documentElement;
const key = "nightingale.language";
try {
    if (localStorage.getItem(key) === "en") {
        root.lang = "en";
        document.body.textContent = "Loading Nightingale…";
    }
} catch {
    console.warn("Nightingale preview cannot read the saved language.");
}

document.addEventListener("nightingale-language", () => {
    window.frameElement?.dispatchEvent(new Event("nightingale-language"));
    try {
        localStorage.setItem(key, root.lang);
    } catch {
        console.warn("Nightingale preview cannot save the language.");
    }
});
