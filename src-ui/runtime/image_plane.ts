import { controllerManager } from '../controller-manager.svelte';
import { decodeImagePlane } from './image_decode';

export type ImageCrop = { left: number; top: number; right: number; bottom: number };
export type ImagePlane = ImageCrop & { png: string };

export async function importImagePlane(composition: string, file: File): Promise<string> {
  const doc = controllerManager.docClient;
  const { documentEpoch, generation } = doc;
  const png = await decodeImagePlane(file);
  if (doc.documentEpoch !== documentEpoch || doc.generation !== generation) {
    throw new Error('The document changed while opening the image. Import it again.');
  }
  const name = file.name.replace(/\.[^.]+$/, '').trim() || 'Image';
  const result = await doc.command<{ id: string }>({ op: 'import_image_plane', composition, name, png });
  return result.id;
}

export async function readImagePlane(id: string): Promise<ImagePlane | null> {
  const doc = controllerManager.docClient;
  const nodes = [id];
  const assets = await doc.command({ op: 'leaf_json', nodes, leaf: 'mesh.asset' });
  if (assets[id] !== 'image') return null;
  const geometry = await doc.command({ op: 'leaf_json', nodes, leaf: 'mesh.geometry' });
  return geometry[id]?.png ? geometry[id] : null;
}

export async function cropImagePlane(node: string, crop: ImageCrop): Promise<void> {
  const { left, top, right, bottom } = crop;
  await controllerManager.docClient.command({ op: 'crop_image_plane', node, bounds: [left, top, right, bottom] });
}
