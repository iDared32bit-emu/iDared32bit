/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UIScrollView`.

pub mod ui_table_view;
pub mod ui_text_view;
use crate::frameworks::core_graphics::{CGFloat, CGPoint, CGRect, CGSize};
use crate::frameworks::foundation::NSInteger;
use crate::frameworks::uikit::ui_geometry::UIEdgeInsets;
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_send, msg_super, nil, objc_classes,
    todo_objc_setter, ClassExports, NSZonePtr, SEL,
};
use crate::Environment;

type UIScrollViewIndicatorStyle = NSInteger;

pub struct UIScrollViewHostObject {
    superclass: super::UIViewHostObject,
    /// UIScrollViewDelegate, weak reference
    delegate: id,
    scroll_enabled: bool,
    content_offset: CGPoint,
    content_size: CGSize,
    /// A finger is down on the scroll view.
    tracking: bool,
    /// That finger has scrolled the content.
    dragging: bool,
    delays_content_touches: bool,
    can_cancel_content_touches: bool,
}
impl_HostObject_with_superclass!(UIScrollViewHostObject);
impl Default for UIScrollViewHostObject {
    fn default() -> Self {
        UIScrollViewHostObject {
            superclass: Default::default(),
            delegate: nil,
            scroll_enabled: true,
            content_offset: CGPoint { x: 0.0, y: 0.0 },
            content_size: CGSize {
                width: 0.0,
                height: 0.0,
            },
            tracking: false,
            dragging: false,
            delays_content_touches: true,
            can_cancel_content_touches: true,
        }
    }
}

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UIScrollView: UIView

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UIScrollViewHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)delegate {
    env.objc.borrow::<UIScrollViewHostObject>(this).delegate
}
- (())setDelegate:(id)delegate {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).delegate = delegate;
}

- (bool)delaysContentTouches {
    env.objc.borrow::<UIScrollViewHostObject>(this).delays_content_touches
}
- (())setDelaysContentTouches:(bool)delays {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).delays_content_touches = delays;
}
- (())setBounces:(id)_bounces {
    // TODO
}
- (bool)canCancelContentTouches {
    env.objc.borrow::<UIScrollViewHostObject>(this).can_cancel_content_touches
}
- (())setCanCancelContentTouches:(bool)can_cancel {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).can_cancel_content_touches = can_cancel;
}
- (bool)touchesShouldCancelInContentView:(id)view {
    let control = env.objc.get_known_class("UIControl", &mut env.mem);
    let class = msg![env; view class];
    !env.objc.class_is_subclass_of(class, control)
}

- (bool)scrollEnabled {
    env.objc.borrow::<UIScrollViewHostObject>(this).scroll_enabled
}
- (())setScrollEnabled:(bool)scroll_enabled {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).scroll_enabled = scroll_enabled;
}

- (())setDirectionalLockEnabled:(bool)enabled {
    todo_objc_setter!(this, enabled);
}

- (())setPagingEnabled:(bool)enabled {
    todo_objc_setter!(this, enabled);
}

- (())setShowsHorizontalScrollIndicator:(bool)value {
    todo_objc_setter!(this, value);
}

- (())setShowsVerticalScrollIndicator:(bool)value {
    todo_objc_setter!(this, value);
}

- (())setScrollIndicatorInsets:(UIEdgeInsets)insets {
    todo_objc_setter!(this, insets);
}

- (())setContentInset:(UIEdgeInsets)insets {
    todo_objc_setter!(this, insets);
}

- (())setScrollsToTop:(bool)value {
    todo_objc_setter!(this, value);
}

- (CGPoint)contentOffset {
    env.objc.borrow::<UIScrollViewHostObject>(this).content_offset
}
- (())setContentOffset:(CGPoint)offset {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).content_offset = offset;
    // Bounds origin should be equals to the content offset
    let mut bounds: CGRect = msg![env; this bounds];
    bounds.origin = offset;
    () = msg![env; this setBounds:bounds];
    () = msg![env; this setNeedsDisplay];
}

// Scrolls as little as needed to show the rect. TODO: animate, rather than
// jumping straight there.
- (())scrollRectToVisible:(CGRect)rect animated:(bool)animated {
    let bounds: CGRect = msg![env; this bounds];
    let content_size: CGSize = msg![env; this contentSize];
    let offset: CGPoint = msg![env; this contentOffset];
    let scroll = |offset: CGFloat, start: CGFloat, length: CGFloat, view: CGFloat,
                  content: CGFloat| {
        let offset = if start < offset {
            start
        } else if start + length > offset + view {
            (start + length - view).min(start)
        } else {
            offset
        };
        offset.min(content - view).max(0.0)
    };
    let new_offset = CGPoint {
        x: scroll(offset.x, rect.origin.x, rect.size.width, bounds.size.width,
                  content_size.width),
        y: scroll(offset.y, rect.origin.y, rect.size.height, bounds.size.height,
                  content_size.height),
    };
    () = msg![env; this setContentOffset:new_offset animated:animated];
}

// TODO: animate, rather than jumping straight there.
- (())setContentOffset:(CGPoint)offset animated:(bool)animated {
    let old_offset: CGPoint = msg![env; this contentOffset];
    if offset == old_offset {
        return;
    }
    () = msg![env; this setContentOffset:offset];
    tell_delegate(env, this, "scrollViewDidScroll:");
    if animated {
        tell_delegate(env, this, "scrollViewDidEndScrollingAnimation:");
    }
}

- (CGSize)contentSize {
    env.objc.borrow::<UIScrollViewHostObject>(this).content_size
}
- (())setContentSize:(CGSize)size {
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).content_size = size;
}

- (())setIndicatorStyle:(UIScrollViewIndicatorStyle)style {
    todo_objc_setter!(this, style);
}
- (())flashScrollIndicators {
    log!("TODO: [(UIScrollView*){:?} flashScrollIndicators] (no indicators drawn)", this);
}

// Scroll views clip by default. Nibs say for themselves.
- (id)initWithFrame:(CGRect)frame {
    let this: id = msg_super![env; this initWithFrame:frame];
    () = msg![env; this setClipsToBounds:true];
    this
}

- (bool)isTracking {
    env.objc.borrow::<UIScrollViewHostObject>(this).tracking
}
- (bool)isDragging {
    env.objc.borrow::<UIScrollViewHostObject>(this).dragging
}
// Scrolling stops as soon as the finger lifts (TODO: deceleration).
- (bool)isDecelerating {
    false
}

- (())touchesBegan:(id)touches // NSSet* of UITouch*
         withEvent:(id)event { // UIEvent*
    env.objc.borrow_mut::<UIScrollViewHostObject>(this).tracking = true;
    () = msg_super![env; this touchesBegan:touches withEvent:event];
}
- (())touchesEnded:(id)touches // NSSet* of UITouch*
         withEvent:(id)event { // UIEvent*
    end_drag(env, this);
    () = msg_super![env; this touchesEnded:touches withEvent:event];
}
- (())touchesCancelled:(id)touches // NSSet* of UITouch*
             withEvent:(id)event { // UIEvent*
    end_drag(env, this);
    () = msg_super![env; this touchesCancelled:touches withEvent:event];
}

- (())touchesMoved:(id)touches // NSSet* of UITouch*
         withEvent:(id)_event { // UIEvent*
    let scroll_enabled: bool = msg![env; this scrollEnabled];
    if !scroll_enabled {
        return;
    }

    let touch_arr: id = msg![env; touches allObjects];
    // Assume single finger touches for now
    let touch: id = msg![env; touch_arr objectAtIndex:0u32];
    let bounds: CGRect = msg![env; this bounds];

    let prev_location: CGPoint = msg![env; touch previousLocationInView:this];
    let prev_x = prev_location.x;
    let prev_y = prev_location.y;

    let new_location: CGPoint = msg![env; touch locationInView:this];
    let y = new_location.y;
    let x = new_location.x;

    let delta_y = y - prev_y;
    let delta_x = x - prev_x;

    let offset: CGPoint = msg![env; this contentOffset];
    let content_size: CGSize = msg![env; this contentSize];

    // Very rudimentary scrolling.
    // We emulate sliding up to scroll down like on the real iPhone.
    let mut new_content_offset: CGPoint = CGPoint { x: offset.x - delta_x, y: offset.y - delta_y };

    // Update content offset within bounds
    new_content_offset.y = new_content_offset.y.min(content_size.height - bounds.size.height).max(0.0);
    new_content_offset.x = new_content_offset.x.min(content_size.width - bounds.size.width).max(0.0);

    // Trigger rerender only if required.
    log_dbg!("content offset: old {:?}, new {:?}", offset, new_content_offset);
    if new_content_offset != offset {
        let host = env.objc.borrow_mut::<UIScrollViewHostObject>(this);
        if !host.dragging {
            host.dragging = true;
            tell_delegate(env, this, "scrollViewWillBeginDragging:");
        }
        () = msg![env; this setContentOffset:new_content_offset];

        let delegate: id = msg![env; this delegate];
        let sel: SEL = env
            .objc
            .register_host_selector("scrollViewDidScroll:".to_string(), &mut env.mem);
        let responds: bool = msg![env; delegate respondsToSelector:sel];
        if responds {
            () = msg![env; delegate scrollViewDidScroll:this];
        }
    }
}

@end

};

/// The finger has lifted: a drag ends, without deceleration.
fn end_drag(env: &mut Environment, this: id) {
    let host = env.objc.borrow_mut::<UIScrollViewHostObject>(this);
    host.tracking = false;
    if !std::mem::take(&mut host.dragging) {
        return;
    }
    let delegate: id = msg![env; this delegate];
    let sel = env.objc.register_host_selector(
        "scrollViewDidEndDragging:willDecelerate:".to_string(),
        &mut env.mem,
    );
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg_send(env, (delegate, sel, this, false));
    }
}

/// Sends `selector` (taking the scroll view) to the delegate, if it has it.
fn tell_delegate(env: &mut Environment, this: id, selector: &str) {
    let delegate: id = msg![env; this delegate];
    let sel = env
        .objc
        .register_host_selector(selector.to_string(), &mut env.mem);
    let responds: bool = msg![env; delegate respondsToSelector:sel];
    if responds {
        () = msg_send(env, (delegate, sel, this));
    }
}
