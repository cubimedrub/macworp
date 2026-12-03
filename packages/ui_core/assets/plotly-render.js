// Draws one Plotly chart. Run through `document::eval` by `components::plotly::PlotlyChart`.
//
// Messages in (dioxus.recv): first {major, url, id, spec: {data, layout}}, later "purge".
// Messages out (dioxus.send): {ok: true} once drawn, or {error: "text"}.
//
// Every Plotly bundle sets the global `window.Plotly`, so two majors on one page would overwrite
// each other. Bundles are therefore loaded one at a time (a promise chain) and each one is moved
// from the global into `window.__macworpPlotly.versions[major]` right after its script ran.
const request = await dioxus.recv();
const registry = (window.__macworpPlotly = window.__macworpPlotly || {
    chain: Promise.resolve(),
    versions: {},
});

function load(major, url) {
    if (!registry.versions[major]) {
        const loading = registry.chain.then(
            () =>
                new Promise((resolve, reject) => {
                    const previous = window.Plotly;
                    const script = document.createElement("script");
                    script.src = url;
                    script.async = true;
                    script.onload = () => {
                        const loaded = window.Plotly;
                        if (previous === undefined) delete window.Plotly;
                        else window.Plotly = previous;
                        if (loaded && loaded !== previous) resolve(loaded);
                        else reject(new Error("Plotly " + major + " did not define window.Plotly"));
                    };
                    script.onerror = () => reject(new Error("Could not load Plotly " + major));
                    document.head.appendChild(script);
                }),
        );
        registry.versions[major] = loading;
        // A failed load is forgotten so the next chart tries again, and never blocks the chain
        loading.catch(() => {
            delete registry.versions[major];
        });
        registry.chain = loading.catch(() => {});
    }
    return registry.versions[major];
}

// The component's box is put into the page by Dioxus after this script was started. With a bundle
// that is loaded already the lookup below would run before that and find nothing, so wait for the
// box (up to 5 s) instead of drawing into nothing and reporting success.
async function waitForElement(id) {
    const deadline = Date.now() + 5000;
    for (;;) {
        const found = document.getElementById(id);
        if (found) return found;
        if (Date.now() > deadline) throw new Error("The box for the chart did not appear");
        await new Promise((resolve) => setTimeout(resolve, 25));
    }
}

let plotly = null;
let element = null;
let observer = null;
try {
    plotly = await load(request.major, request.url);
    element = await waitForElement(request.id);
    await plotly.newPlot(element, request.spec.data, request.spec.layout || {}, {
        responsive: true,
        displaylogo: false,
    });
    // Plotly makes its own `.plot-container` inside the box; a flex container there centres a
    // chart that is narrower than the box (`layout.width`)
    const container = element.querySelector(".plot-container");
    if (container) container.classList.add("d-flex", "justify-content-center");
    // The box must be as high as the chart Plotly drew: it sizes the chart from its own layout
    // (default height 450, or `layout.height`), not from the box, so the box height follows
    // the chart after every draw and resize.
    const fit = () => {
        const height = element._fullLayout && element._fullLayout.height;
        if (height) element.style.minHeight = height + "px";
    };
    element.on("plotly_afterplot", fit);
    fit();
    // `responsive` only follows the window. The box also changes width on its own (a scrollbar
    // appears under the chart, the card or sidebar settles), so follow the box itself, debounced
    // by 100 ms while it is dragged. Only a width change redraws: the chart's own height
    // changes the box height and must not loop.
    let width = element.clientWidth;
    let timer = null;
    observer = new ResizeObserver(() => {
        if (element.clientWidth === width) return;
        clearTimeout(timer);
        timer = setTimeout(() => {
            width = element.clientWidth;
            plotly.Plots.resize(element);
        }, 100);
    });
    observer.observe(element);
    // The first draw may have measured a box that was not laid out yet
    requestAnimationFrame(() => plotly.Plots.resize(element));
    dioxus.send({ ok: true });
} catch (error) {
    dioxus.send({ error: String(error && error.message ? error.message : error) });
}
// Stay alive until the component goes away, then free the chart
await dioxus.recv();
if (observer) observer.disconnect();
if (plotly && element) plotly.purge(element);
