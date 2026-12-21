// A JS island: bundled by `rusty dev` / `rusty build` (esbuild), served from /_rusty/js/,
// and mounted on <JsIsland module="chart" props={..}> when it scrolls into view.
// Chart.js comes from npm: `rusty add chart.js` put it in package.json and the lockfile.
import {
  BarController,
  BarElement,
  CategoryScale,
  Chart,
  LinearScale,
  Tooltip,
} from "chart.js";

Chart.register(BarController, BarElement, CategoryScale, LinearScale, Tooltip);

/** The props the page passes (serialized with serde on the server). */
type Props = { title: string; labels: string[]; values: number[] };

/** Called with the <rusty-js> element and its props. Return a cleanup function (optional). */
export function mount(el: HTMLElement, props: Props) {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("role", "img");
  canvas.setAttribute("aria-label", props.title);
  el.replaceChildren(canvas);
  const chart = new Chart(canvas, {
    type: "bar",
    data: {
      labels: props.labels,
      datasets: [
        {
          label: props.title,
          data: props.values,
          backgroundColor: "#e8553a",
          borderRadius: 4,
        },
      ],
    },
    options: {
      responsive: true,
      maintainAspectRatio: false,
      plugins: { legend: { display: false } },
      scales: {
        x: { ticks: { color: "#9b988f" }, grid: { display: false } },
        y: { ticks: { color: "#9b988f" }, grid: { color: "#34332f" } },
      },
    },
  });
  return () => chart.destroy();
}
