/** @type {import('tailwindcss').Config} */
module.exports = {
    content: ["./index.html", "./src/**/*.{html,js,svelte,ts}"],
    theme: {
        extend: {
            colors: {
                background: "#181818",
                menu: "#212121",
                hover: "#3D3D3D",
                darker: "#0A0A0A",
                accent: "var(--accent, #ef4444)",
                accent_hover: "var(--accent-hover, #dc2626)",
            },
        },
        fontFamily: {
            sans: ["Quicksand"],
        },
    },
    plugins: [],
};

