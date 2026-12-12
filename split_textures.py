#!/usr/bin/env python3
"""Extract individual sprites from texture.png based on blocks.json"""

import json
import os
from PIL import Image

def slug(value: str) -> str:
    """Convert a name to a safe filename slug (matches Rust's block_texture_slug)"""
    out = []
    last_underscore = False
    for character in value.lower():
        if character.isalnum():
            out.append(character)
            last_underscore = False
        elif not last_underscore and out:
            out.append('_')
            last_underscore = True
    # Remove trailing underscores
    while out and out[-1] == '_':
        out.pop()
    return ''.join(out)

def block_texture_slug(name: str, variant: str = "") -> str:
    """Generate the filename for a block texture"""
    base = slug(name)
    suffix = slug(variant)
    if not suffix:
        return base
    return f"{base}_{suffix}"

def main():
    # Load the atlas
    atlas_path = "assets/texture.png"
    json_path = "assets/blocks.json"
    output_dir = "assets/textures/blocks"
    
    atlas = Image.open(atlas_path).convert("RGBA")
    print(f"Atlas size: {atlas.size}")
    
    with open(json_path) as f:
        data = json.load(f)
    
    os.makedirs(output_dir, exist_ok=True)
    
    for sprite in data["blocks"]:
        name = sprite["name"]
        x = sprite["x"]
        y = sprite["y"]
        w = sprite["w"]
        h = sprite["h"]
        
        # Determine variant
        variant = ""
        if "face" in sprite:
            variant = sprite["face"]
        elif "plant" in sprite:
            variant = str(sprite["plant"])
        
        # Generate filename
        filename = block_texture_slug(name, variant) + ".png"
        output_path = os.path.join(output_dir, filename)
        
        # Extract sprite
        # Note: PIL uses (left, upper, right, lower) for crop
        sprite_img = atlas.crop((x, y, x + w, y + h))
        
        # Save
        sprite_img.save(output_path)
        print(f"Extracted: {filename} ({w}x{h} at {x},{y}) <- {name} {variant}")

    print(f"\nDone! Extracted {len(data['blocks'])} sprites to {output_dir}")

if __name__ == "__main__":
    main()