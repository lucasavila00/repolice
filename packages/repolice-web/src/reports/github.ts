// The links to GitHub.

const link = (repository: string, view: string, path: string): string =>
  `https://github.com/${[...repository.split("/"), view, "HEAD", ...path.split("/")].map(encodeURIComponent).join("/")}`;

/** A file or a folder of the newest main branch: a line can be at another place now. */
export const github = (repository: string, path: string): string => link(repository, "blob", path);

/** The commits that changed a file or a folder. */
export const history = (repository: string, path: string): string => link(repository, "commits", path);

export const commit = (repository: string, hash: string): string => `https://github.com/${repository}/commit/${hash}`;
