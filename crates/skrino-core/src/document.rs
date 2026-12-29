//! Document = base screenshot + ordered annotations + non-destructive crop,
//! with undo/redo.

use crate::annotation::{Annotation, Rect};
use image::RgbaImage;

/// The base image never changes. History stores the inverse operation,
/// moving point lists and strings between the canvas and history on undo.
pub struct Document {
    base: RgbaImage,
    annotations: Vec<Annotation>,
    crop: Option<Rect>,
    undo_stack: Vec<Edit>,
    redo_stack: Vec<Edit>,
}

enum Edit {
    Remove(usize),
    Insert(usize, Annotation),
    Replace(usize, Annotation),
    Crop(Option<Rect>),
    // Compatibility for callers making arbitrary changes via annotations_mut.
    Snapshot(Vec<Annotation>),
}

impl Document {
    pub fn new(base: RgbaImage) -> Self {
        Self {
            base,
            annotations: Vec::new(),
            crop: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn base(&self) -> &RgbaImage {
        &self.base
    }

    pub fn annotations(&self) -> &[Annotation] {
        &self.annotations
    }

    pub fn crop(&self) -> Option<Rect> {
        self.crop
    }

    fn remember(&mut self, edit: Edit) {
        self.undo_stack.push(edit);
        self.redo_stack.clear();
    }

    /// Save a full snapshot only for arbitrary changes to the annotation list.
    pub fn push_undo(&mut self) {
        self.remember(Edit::Snapshot(self.annotations.clone()));
    }

    pub fn add_annotation(&mut self, a: Annotation) {
        self.remember(Edit::Remove(self.annotations.len()));
        self.annotations.push(a);
    }

    /// Start a gesture on a single annotation. Only that annotation needs
    /// to be restored, even if the gesture spans many pointer events.
    pub fn begin_edit(&mut self, index: usize) {
        if let Some(item) = self.annotations.get(index) {
            self.remember(Edit::Replace(index, item.clone()));
        }
    }

    /// Call push_undo before arbitrary modifications, or begin_edit before
    /// modifying just one item in place.
    pub fn annotations_mut(&mut self) -> &mut Vec<Annotation> {
        &mut self.annotations
    }

    pub fn remove_annotation(&mut self, index: usize) {
        if index < self.annotations.len() {
            let removed = self.annotations.remove(index);
            self.remember(Edit::Insert(index, removed));
        }
    }

    pub fn set_crop(&mut self, crop: Option<Rect>) {
        if self.crop != crop {
            self.remember(Edit::Crop(self.crop));
            self.crop = crop;
        }
    }

    fn apply(&mut self, edit: Edit) -> Edit {
        match edit {
            Edit::Remove(i) => Edit::Insert(i, self.annotations.remove(i)),
            Edit::Insert(i, a) => {
                self.annotations.insert(i, a);
                Edit::Remove(i)
            }
            Edit::Replace(i, a) => Edit::Replace(i, std::mem::replace(&mut self.annotations[i], a)),
            Edit::Crop(crop) => Edit::Crop(std::mem::replace(&mut self.crop, crop)),
            Edit::Snapshot(items) => {
                Edit::Snapshot(std::mem::replace(&mut self.annotations, items))
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            let inverse = self.apply(prev);
            self.redo_stack.push(inverse);
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            let inverse = self.apply(next);
            self.undo_stack.push(inverse);
        }
    }

    /// Next number for the Counter tool: 1 + highest existing badge number.
    pub fn next_counter_number(&self) -> u32 {
        self.annotations
            .iter()
            .filter_map(|a| match a {
                Annotation::Counter { number, .. } => Some(*number),
                _ => None,
            })
            .max()
            .map_or(1, |n| n + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Point};

    fn badge(n: u32) -> Annotation {
        Annotation::Counter {
            number: n,
            pos: Point::new(0.0, 0.0),
            radius: 12.0,
            color: Color::rgb(0, 0, 0),
        }
    }

    #[test]
    fn mixed_history_preserves_order_crop_and_branches() {
        let mut d = Document::new(RgbaImage::new(10, 10));
        d.add_annotation(badge(1));
        d.add_annotation(badge(2));
        d.begin_edit(1);
        d.annotations_mut()[1] = badge(3);
        d.annotations_mut()[1] = badge(4);
        d.remove_annotation(0);
        let crop = Some(Rect::from_points(
            Point::new(1.0, 2.0),
            Point::new(6.0, 7.0),
        ));
        d.set_crop(crop);
        d.push_undo();
        d.annotations_mut().clear();
        d.undo();
        assert_eq!(d.annotations(), &[badge(4)]);
        assert_eq!(d.crop(), crop);
        for _ in 0..3 {
            d.undo();
        }
        assert_eq!(d.annotations(), &[badge(1), badge(2)]);
        assert_eq!(d.crop(), None);
        d.undo();
        d.undo();
        assert!(!d.can_undo());
        for _ in 0..5 {
            d.redo();
        }
        assert_eq!(d.annotations(), &[badge(4)]);
        assert_eq!(d.crop(), crop);
        d.add_annotation(badge(5));
        assert!(!d.can_redo());
    }
}
