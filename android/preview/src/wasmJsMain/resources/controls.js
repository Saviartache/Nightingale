const stage = document.querySelector("main");
const screenFrame = document.querySelector("#screen");
const dimensions = document.querySelector("#dimensions");
const device = document.querySelector("#device");
const rotate = document.querySelector("#rotate");
const demo = document.querySelector("#demo");
let landscape = false;

const labels = Array.from(document.querySelectorAll("[data-en]"), node => ({
    node, ru: node.getAttribute("aria-label") || node.title || node.textContent,
}));

function localize() {
    const lang = screenFrame.contentDocument?.documentElement?.lang === "en" ? "en" : "ru";
    document.documentElement.lang = lang;
    for (const {node, ru} of labels) {
        const label = lang === "en" ? node.dataset.en : ru;
        if (node.hasAttribute("aria-label")) node.setAttribute("aria-label", label);
        if (node.title) node.title = label;
        if (node.matches("option, span")) node.textContent = label;
    }
}

function resize() {
    const auto = device.value === "auto";
    const gap = auto ? 0 : 44;
    const availableWidth = Math.max(1, stage.clientWidth - gap);
    const availableHeight = Math.max(1, stage.clientHeight - gap);
    const size = auto ? [availableWidth, availableHeight] : device.value.split("x").map(Number);
    const [width, height] = !auto && landscape ? size.reverse() : size;
    const zoom = Math.min(1, availableWidth / width, availableHeight / height);
    dimensions.textContent = `${width} × ${height}`;
    rotate.disabled = auto;
    screenFrame.classList.toggle("framed", !auto);
    screenFrame.width = width;
    screenFrame.height = height;
    screenFrame.style.transform = `translate(-50%, -50%) scale(${zoom})`;
}

function restart() {
    screenFrame.src = demo.checked ? "screen.html" : "screen.html?empty";
}

new ResizeObserver(resize).observe(stage);
screenFrame.addEventListener("load", localize);
screenFrame.addEventListener("nightingale-language", localize);
localize();
device.addEventListener("change", resize);
rotate.addEventListener("click", () => {
    landscape = !landscape;
    resize();
});
demo.addEventListener("change", restart);
document.querySelector("#reset").addEventListener("click", restart);
resize();
if (!demo.checked) restart();
