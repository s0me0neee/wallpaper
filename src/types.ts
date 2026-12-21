export interface AppConfig {
  image_dir: string | null;
  order: string;
  number_of_cols: number;
  subdir: boolean;
  window_width: number;
  window_height: number;
  skip_set_wallpaper: boolean;
}

export interface ImageEntry {
  load_id: number;
  index: number;
  path: string;
  thumbnail: string;
  modified: number;
  size: number;
}

export interface LoadDone {
  load_id: number;
  loaded: number;
  skipped: number;
}
