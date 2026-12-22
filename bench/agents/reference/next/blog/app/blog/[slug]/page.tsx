import type { Metadata } from "next";
import { notFound } from "next/navigation";
import { html, posts } from "@/lib/posts";

type Props = { params: Promise<{ slug: string }> };

// Render a post that was not built before answering, so that an unknown one is a real 404.
export const ensureStatic = "navigation";
export const generateStaticParams = () => posts().map(({ slug }) => ({ slug }));

async function find({ params }: Props) {
  const { slug } = await params;
  return posts().find((post) => post.slug === slug) ?? notFound();
}

export async function generateMetadata(props: Props): Promise<Metadata> {
  const { title, description } = await find(props);
  return { title: `${title} · Field Notes`, description, openGraph: { title, description } };
}

export default async function Page(props: Props) {
  const post = await find(props);
  return (
    <main>
      <h1>{post.title}</h1>
      <time>{post.date}</time>
      <div dangerouslySetInnerHTML={{ __html: html(post.body) }} />
    </main>
  );
}
