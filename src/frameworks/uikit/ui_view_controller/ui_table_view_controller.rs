/*
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/.
 */
//! `UITableViewController`.

use super::{get_nib_name, UIViewControllerHostObject};
use crate::frameworks::core_graphics::CGRect;
use crate::frameworks::foundation::{NSInteger, NSUInteger};
use crate::objc::{
    id, impl_HostObject_with_superclass, msg, msg_class, msg_super, nil, objc_classes, release,
    ClassExports, NSZonePtr,
};

const UIViewAutoresizingFlexibleWidth: NSUInteger = 1 << 1;
const UIViewAutoresizingFlexibleHeight: NSUInteger = 1 << 4;

#[derive(Default)]
struct UITableViewControllerHostObject {
    superclass: UIViewControllerHostObject,
    /// `UITableViewStyle`
    style: NSInteger,
    /// The table has appeared before, so it isn't reloaded again.
    appeared: bool,
    /// The inverse of `clearsSelectionOnViewWillAppear`.
    keeps_selection: bool,
}
impl_HostObject_with_superclass!(UITableViewControllerHostObject);

pub const CLASSES: ClassExports = objc_classes! {

(env, this, _cmd);

@implementation UITableViewController: UIViewController

+ (id)allocWithZone:(NSZonePtr)_zone {
    let host_object = Box::<UITableViewControllerHostObject>::default();
    env.objc.alloc_object(this, host_object, &mut env.mem)
}

- (id)initWithStyle:(NSInteger)style { // UITableViewStyle
    let this: id = msg![env; this initWithNibName:nil bundle:nil];
    if this != nil {
        env.objc.borrow_mut::<UITableViewControllerHostObject>(this).style = style;
    }
    this
}

// From the nib if there is one, else a table view of the given style,
// with this controller as its data source and delegate.
- (())loadView {
    let bundle = env.objc.borrow::<UIViewControllerHostObject>(this).bundle;
    let bundle: id = if bundle == nil {
        msg_class![env; NSBundle mainBundle]
    } else {
        bundle
    };
    let nib_name = get_nib_name(env, this, bundle);
    if nib_name != nil {
        release(env, nib_name);
        () = msg_super![env; this loadView];
        let table: id = msg![env; this view];
        let data_source: id = msg![env; table dataSource];
        if data_source == nil {
            () = msg![env; table setDataSource:this];
        }
        let delegate: id = msg![env; table delegate];
        if delegate == nil {
            () = msg![env; table setDelegate:this];
        }
        return;
    }
    let style = env.objc.borrow::<UITableViewControllerHostObject>(this).style;
    let screen: id = msg_class![env; UIScreen mainScreen];
    let frame: CGRect = msg![env; screen applicationFrame];
    let table: id = msg_class![env; UITableView alloc];
    let table: id = msg![env; table initWithFrame:frame style:style];
    let mask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    () = msg![env; table setAutoresizingMask:mask];
    () = msg![env; table setDataSource:this];
    () = msg![env; table setDelegate:this];
    () = msg![env; this setView:table];
    release(env, table);
}

- (id)tableView {
    msg![env; this view]
}
- (())setTableView:(id)table { // UITableView*
    () = msg![env; this setView:table];
}

- (bool)clearsSelectionOnViewWillAppear {
    !env.objc.borrow::<UITableViewControllerHostObject>(this).keeps_selection
}
- (())setClearsSelectionOnViewWillAppear:(bool)clears {
    env.objc.borrow_mut::<UITableViewControllerHostObject>(this).keeps_selection = !clears;
}

// Reloads the table the first time, and clears its selection each time.
- (())viewWillAppear:(bool)animated {
    () = msg_super![env; this viewWillAppear:animated];
    let table: id = msg![env; this view];
    let host = env.objc.borrow_mut::<UITableViewControllerHostObject>(this);
    if !std::mem::replace(&mut host.appeared, true) {
        () = msg![env; table reloadData];
    } else if !host.keeps_selection {
        let path: id = msg![env; table indexPathForSelectedRow];
        if path != nil {
            () = msg![env; table deselectRowAtIndexPath:path animated:animated];
        }
    }
}

- (())setEditing:(bool)editing animated:(bool)animated {
    () = msg_super![env; this setEditing:editing animated:animated];
    let table: id = msg![env; this view];
    () = msg![env; table setEditing:editing animated:animated];
}

@end

};
