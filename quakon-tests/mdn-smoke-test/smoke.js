// Proves that scripting, DOM mutation and CSS all work.
document.getElementById("status").textContent = "JavaScript is running.";
const list = document.getElementById("list");
for (const name of ["layout", "styles", "scripting"]) {
  const item = document.createElement("li");
  item.textContent = name + " ok";
  list.appendChild(item);
}
