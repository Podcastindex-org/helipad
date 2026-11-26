document.addEventListener("DOMContentLoaded", () => {
    const button = document.getElementById("toggle-password");
    const password = document.getElementById("password");
    if (!button || !password) return;

    button.addEventListener("click", () => {
        password.type = password.type === "password" ? "text" : "password";
    });
});
