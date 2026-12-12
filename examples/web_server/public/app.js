fetch("/api/hello")
  .then((r) => r.json())
  .then((data) => {
    document.getElementById("api").textContent = JSON.stringify(data);
  })
  .catch((err) => {
    document.getElementById("api").textContent = "error: " + err;
  });
