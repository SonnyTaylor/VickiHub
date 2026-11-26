import animate from "tailwindcss-animate";

/** @type {import('tailwindcss').Config} */
export default {
  darkMode: ["class"],
  content: ["./index.html", "./src/**/*.{ts,tsx}"],
  theme: {
    extend: {
      colors: {
        border: "hsl(var(--border))",
        input: "hsl(var(--input))",
        ring: "hsl(var(--ring))",
        background: "hsl(var(--background))",
        foreground: "hsl(var(--foreground))",
        primary: {
          DEFAULT: "hsl(var(--primary))",
          foreground: "hsl(var(--primary-foreground))",
        },
        secondary: {
          DEFAULT: "hsl(var(--secondary))",
          foreground: "hsl(var(--secondary-foreground))",
        },
        destructive: {
          DEFAULT: "hsl(var(--destructive))",
          foreground: "hsl(var(--destructive-foreground))",
        },
        muted: {
          DEFAULT: "hsl(var(--muted))",
          foreground: "hsl(var(--muted-foreground))",
        },
        accent: {
          DEFAULT: "hsl(var(--accent))",
          foreground: "hsl(var(--accent-foreground))",
        },
        popover: {
          DEFAULT: "hsl(var(--popover))",
          foreground: "hsl(var(--popover-foreground))",
        },
        card: {
          DEFAULT: "hsl(var(--card))",
          foreground: "hsl(var(--card-foreground))",
        },
        neon: {
          pink: "#ff48a0",
          orange: "#ff963c",
          teal: "#3cdcd2",
          violet: "#a86bff",
          green: "#5adc78",
          red: "#ff5a5a",
        },
      },
      borderRadius: {
        lg: "var(--radius)",
        md: "calc(var(--radius) - 4px)",
        sm: "calc(var(--radius) - 8px)",
      },
      fontFamily: {
        sans: ['"Inter Variable"', "Inter", '"Segoe UI Variable"', "system-ui", "sans-serif"],
        mono: ['"JetBrains Mono"', "ui-monospace", "SFMono-Regular", "Consolas", "monospace"],
      },
      backgroundImage: {
        "brand-gradient": "linear-gradient(100deg, #ff48a0 0%, #ff7a5c 55%, #ff963c 100%)",
        "glass-gradient":
          "linear-gradient(160deg, hsl(268 40% 14% / 0.86) 0%, hsl(264 45% 8% / 0.76) 100%)",
      },
      boxShadow: {
        glow: "0 0 0 1px hsl(330 100% 64% / 0.22), 0 24px 70px -28px hsl(330 100% 64% / 0.55)",
        "glow-orange": "0 18px 60px -24px hsl(24 100% 62% / 0.55)",
        inset: "inset 0 1px 0 0 hsl(0 0% 100% / 0.06)",
      },
      keyframes: {
        aurora: {
          "0%, 100%": { transform: "translate3d(-6%, -4%, 0) scale(1.05)" },
          "50%": { transform: "translate3d(6%, 4%, 0) scale(1.15)" },
        },
        float: {
          "0%, 100%": { transform: "translateY(0)" },
          "50%": { transform: "translateY(-6px)" },
        },
        shimmer: {
          "0%": { backgroundPosition: "-200% 0" },
          "100%": { backgroundPosition: "200% 0" },
        },
        "spin-slow": {
          "0%": { transform: "rotate(0deg)" },
          "100%": { transform: "rotate(360deg)" },
        },
      },
      animation: {
        aurora: "aurora 22s ease-in-out infinite",
        float: "float 7s ease-in-out infinite",
        shimmer: "shimmer 2.6s linear infinite",
        "spin-slow": "spin-slow 1.1s linear infinite",
      },
    },
  },
  plugins: [animate],
};
