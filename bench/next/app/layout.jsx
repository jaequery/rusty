export const metadata = {
  title: { default: "Bench", template: "%s · Bench" },
};

export default function RootLayout({ children }) {
  return (
    <html lang="en">
      <head>
        <link rel="stylesheet" href="/style.css" />
      </head>
      <body>
        <header>
          <nav>
            <a href="/">Home</a>
            <a href="/list">List</a>
            <a href="/items/42">Item 42</a>
            <a href="/counter">Counter</a>
          </nav>
        </header>
        {children}
        <footer>Benchmark app</footer>
      </body>
    </html>
  );
}
