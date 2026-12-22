import type { Metadata } from "next";
import Link from "next/link";
import { posts } from "@/lib/posts";

export const metadata: Metadata = { title: "Field Notes", description: "Short notes from outdoors and indoors." };

export default function Page() {
  return (
    <main>
      <h1>Field Notes</h1>
      {posts().map((post) => (
        <article key={post.slug}>
          <h2>
            <Link href={`/blog/${post.slug}`}>{post.title}</Link>
          </h2>
          <time>{post.date}</time>
          <p>{post.description}</p>
        </article>
      ))}
    </main>
  );
}
